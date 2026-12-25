use std::sync::atomic::Ordering;

use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{Color, Game, GameStatus, PieceCode, PieceKind, Rules, WinReason};

use super::*;
use crate::search::alphabeta::royal::{
    captured_last_royal, captures_all_royals, captures_last_royal,
};

struct NoAdvice;

impl Advice for NoAdvice {
    fn lookup(&mut self, _: &mut minase_core::Position, _: Move, _: u32) -> Option<(Claim, u32)> {
        None
    }

    fn research(
        &mut self,
        _: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        None
    }
}

fn mate_fixture(sfen: &str, rules: &str) -> Game {
    let codes = minase_core::rules::parse_rule_set(rules).unwrap();
    let rules = Rules::from_codes(&codes).unwrap();
    let position = minase_core::notation::sfen::parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    Game::from_position(rules, position)
}

fn internal_fixture(sfen: &str) -> Game {
    mate_fixture(sfen, E1_E2)
}

fn referee(game: &Game) -> MateReferee {
    MateReferee::new(game.position(), game.rules().into())
}

fn referee_after(game: &Game, moves: &[Move]) -> MateReferee {
    let mut referee = referee(game);
    for &mv in moves {
        assert_eq!(referee.play(mv).unwrap().0, Status::Ongoing);
    }
    referee
}

fn oracle_line(game: &Game) -> reference::Line {
    reference::Line::new(game.position(), game.rules().into())
}

fn shortest_mate_plies(game: &Game, attacker: Color, limit: u32) -> Option<u32> {
    oracle_line(game).shortest(attacker, limit)
}

fn internal_query(limit: u32) -> InternalQuery<'static> {
    InternalQuery {
        limit,
        attacker: Color::Black,
        prefer_escaping_reply: false,
        disproof_line: None,
    }
}

fn internal_work(stop: &AtomicBool) -> Work<'_, '_, '_> {
    Work {
        limit: 128,
        stats: MateStats::EMPTY,
        stop,
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    }
}

fn replay_checking_moves(game: &Game, attacker: Color, line: &[Move]) -> reference::Line {
    let mut replay = oracle_line(game);
    for &mv in line {
        replay.play_checking_move(attacker, mv).unwrap();
    }
    replay
}

fn assert_checking_win(game: &Game, attacker: Color, line: &[Move]) {
    replay_checking_moves(game, attacker, line).assert_win(attacker);
}

#[test]
fn article_21_internal_query_resolves_finished_and_zero_limit_without_visits() {
    let attack = internal_fixture(CAPTURE_IN_ONE);
    let defense = internal_fixture("11k/12/12/12/12/12/12/12/12/12/r11/K11 w - 1");
    let exhaustion = mate_fixture(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 w - 1",
        "L0,P0,R1,E0,E1",
    );
    let finish = |game: &Game, text, result| {
        let mut referee = referee(game);
        assert_eq!(
            referee.play(fixture_move(game, text)).unwrap().0,
            Status::Finished(result)
        );
        referee
    };
    let capture = |winner| GameResult::Win {
        winner,
        reason: WinReason::RoyalCapture,
    };
    let stop = AtomicBool::new(false);
    for (mut referee, limit, expected) in [
        (
            finish(&attack, "1b1a", capture(Color::Black)),
            0,
            InternalAnswer::Mate {
                first_move: None,
                upper_bound: 0,
                upper_bound_line: vec![],
            },
        ),
        (
            finish(&defense, "12k12l", capture(Color::White)),
            1,
            InternalAnswer::NoMate {
                reply: None,
                line: vec![],
            },
        ),
        (
            finish(
                &exhaustion,
                "1a1b",
                GameResult::Draw {
                    reason: minase_core::DrawReason::PieceExhaustion,
                },
            ),
            1,
            InternalAnswer::NoMate {
                reply: None,
                line: vec![],
            },
        ),
        (
            referee(&attack),
            0,
            InternalAnswer::NoMate {
                reply: None,
                line: vec![],
            },
        ),
    ] {
        let mut work = internal_work(&stop);
        let answer = query_internal(
            &mut referee,
            internal_query(limit),
            &mut ReuseTable::default(),
            &mut work,
            &mut NoAdvice,
            |_, _, _| panic!("terminal and zero-bound queries do not search"),
        );
        assert_eq!(answer, expected);
        assert_eq!(work.stats.visits(), 0);
    }
}

#[test]
fn articles_21_and_32_internal_query_returns_only_the_existential_root_move() {
    use minase_core::notation::usi;

    let stop = AtomicBool::new(false);
    let mut work = internal_work(&stop);
    let mut table = ReuseTable::default();
    let capture = internal_fixture("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let first = usi::parse(capture.position(), "1b1a").unwrap();
    assert_eq!(
        query_internal(
            &mut referee(&capture),
            internal_query(1),
            &mut table,
            &mut work,
            &mut NoAdvice,
            |_, _, _| Ok((Claim::Proof, Some(first), false))
        ),
        InternalAnswer::Mate {
            first_move: Some(first),
            upper_bound: 1,
            upper_bound_line: vec![first]
        }
    );

    let mut checked = internal_fixture("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1");
    let check = usi::parse(checked.position(), "2c1c").unwrap();
    let mut referee = referee_after(&checked, &[check]);
    checked.play(check).unwrap();
    let reply = usi::parse(checked.position(), "1a2b").unwrap();
    assert_eq!(
        query_internal(
            &mut referee,
            internal_query(1),
            &mut table,
            &mut work,
            &mut NoAdvice,
            |_, _, _| Ok((Claim::Disproof, Some(reply), true))
        ),
        InternalAnswer::NoMate {
            reply: Some(reply),
            line: vec![],
        }
    );

    let answer = query_internal(
        &mut referee,
        internal_query(2),
        &mut table,
        &mut work,
        &mut NoAdvice,
        |_, _, _| Ok((Claim::Proof, None, false)),
    );
    let InternalAnswer::Mate {
        first_move,
        upper_bound,
        upper_bound_line,
    } = answer
    else {
        panic!("expected a verified mate, got {answer:?}");
    };
    assert_eq!(
        (first_move, upper_bound, upper_bound_line.len()),
        (None, 2, 2)
    );
    assert_checking_win(&checked, Color::Black, &upper_bound_line);
}

#[test]
fn article_32_e1_public_upper_bound_counts_until_referee_adjudication() {
    let mut solver = MateSolver::with_entry_count(1024).unwrap();
    let stop = AtomicBool::new(false);
    let sfen = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
    for (game, budget, status, height) in [
        (
            mate_fixture(sfen, "L0,P0,R1,E2"),
            128,
            MateStatus::Mate,
            Some(1),
        ),
        (internal_fixture(sfen), 128, MateStatus::Mate, Some(3)),
        (
            mate_fixture(sfen, "L0,P0,R1,E0,E1"),
            128,
            MateStatus::Mate,
            Some(3),
        ),
        (
            internal_fixture("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1"),
            128,
            MateStatus::NoMate,
            None,
        ),
        (internal_fixture(sfen), 0, MateStatus::Unknown, None),
    ] {
        let result = solver
            .solve(
                game.position(),
                game.rules().into(),
                MateGoal::Any,
                budget,
                NonZeroU32::new(3).unwrap(),
                &stop,
                &ZeroClock,
            )
            .unwrap();
        assert_eq!(result.verified_status(), status);
        assert_eq!(result.upper_bound(), height);
        if let Some(height) = height {
            assert_eq!(result.upper_bound_moves(), Some(result.moves()));
            assert_eq!(result.upper_bound(), Some(result.moves().len() as u32));
            assert_upper_bound(&game, &result, height);
        } else {
            assert_eq!(result.upper_bound_moves(), None);
            assert!(result.moves().is_empty());
        }
        if status == MateStatus::Unknown {
            assert_eq!(result.reason(), Some(MateReason::NodeBudget));
        }
    }
}

#[test]
fn internal_query_preserves_proposal_rejection_and_incompletion_reasons() {
    let game = internal_fixture("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1");
    let check = minase_core::notation::usi::parse(game.position(), "2c1c").unwrap();
    let stop = AtomicBool::new(false);
    for (proposed, budget, expected) in [
        (Err(MateReason::Stopped), 128, MateReason::Stopped),
        (
            Ok((Claim::Proof, Some(check), true)),
            128,
            MateReason::Contradiction,
        ),
        (
            Ok((Claim::Proof, Some(check), true)),
            0,
            MateReason::NodeBudget,
        ),
    ] {
        let mut work = internal_work(&stop);
        work.limit = budget;
        let answer = query_internal(
            &mut referee(&game),
            internal_query(1),
            &mut ReuseTable::default(),
            &mut work,
            &mut NoAdvice,
            |_, _, _| proposed,
        );
        assert_eq!(answer, InternalAnswer::Unknown(expected));
        assert_eq!(
            work.stats.visits() != 0,
            expected == MateReason::Contradiction
        );
    }
}

#[test]
fn capacity_rejects_zero_overflow_and_unreservable_storage() {
    let max_size_mib = usize::MAX / (1024 * 1024);
    assert_eq!(MateSolver::new(0).err(), Some(MateSolverError::Empty));
    assert_eq!(
        MateSolver::new(max_size_mib + 1).err(),
        Some(MateSolverError::SizeOverflow)
    );
    // バイト換算は成功するが、切り下げ後も Vec が持てる最大バイト数を超える。
    // 実際の空きメモリに依存せず確保失敗を検査できる。
    assert_eq!(
        MateSolver::new(max_size_mib).err(),
        Some(MateSolverError::AllocationFailed)
    );
}

#[test]
fn capacity_rounds_down_to_power_of_two_entries() {
    assert_eq!(entry_count(1), Ok(65_536));
    assert_eq!(entry_count(3), Ok(131_072));
}

#[test]
fn one_mib_solver_respects_table_budget_shares_and_total() {
    let mut solver = MateSolver::new(1).unwrap();
    let bytes = solver.table.reserved_bytes_for_test();
    assert_eq!(bytes, 1024 * 1024);

    let (reuse_records, reuse_bytes) = solver.reuse.capacity_for_test();
    let (lower_bound_records, lower_bound_bytes) = solver.lower_bound.capacity_for_test();
    // The documented budgets yield 983 reuse records and 546 records per lower-bound face.
    assert_eq!((reuse_records, lower_bound_records), (983, 546));

    let total = bytes + reuse_bytes + lower_bound_bytes;
    let limit = 21 * bytes / 16;
    assert!(total <= limit, "reserved {total} bytes, limit is {limit}");

    let game = internal_fixture("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let position = game.position();

    for key in 0..=983 {
        solver.reuse.insert(key, position, 5, None);
    }
    assert_eq!(
        solver.reuse.lookup(982, position),
        reuse::Lookup::Match {
            remaining_plies: 5,
            next_move: None,
        },
    );
    assert_eq!(solver.reuse.lookup(983, position), reuse::Lookup::Miss);

    let bound = lower_bound::Guarantee::Finite(5);

    for key in 0..1092 {
        solver.lower_bound.insert(key, position, bound);
    }
    assert_eq!(solver.lower_bound.lookup(0, position), Some(bound));

    solver.lower_bound.insert(1092, position, bound);
    assert_eq!(solver.lower_bound.lookup(0, position), None);
    assert_eq!(solver.lower_bound.lookup(546, position), Some(bound));
}

#[test]
fn root_preconditions_are_checked_in_order_before_a_stopped_search() {
    let blocked = blocked_attacker(false);
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    for (case, game, max_ply, expected) in [
        (
            "over limit with no defending royal and no legal moves",
            &blocked,
            MAX_PLY + 1,
            MateSolveError::MaxPlyExceeded {
                max_ply: MAX_PLY + 1,
            },
        ),
        (
            "blocked with no defending royal",
            &blocked,
            MAX_PLY,
            MateSolveError::InvalidDefenderRoyals { count: 0 },
        ),
    ] {
        assert_eq!(
            solver
                .solve(
                    game.position(),
                    game.rules().into(),
                    MateGoal::Any,
                    0,
                    NonZeroU32::new(max_ply).unwrap(),
                    &AtomicBool::new(true),
                    &ZeroClock,
                )
                .map(|_| ()),
            Err(expected),
            "{case}"
        );
    }
}

#[test]
fn solve_accepts_the_mate_ply_limit_but_rejects_one_more() {
    let game = internal_fixture(CAPTURE_IN_ONE);
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let stop = AtomicBool::new(false);
    let mut solve = |max_ply| {
        solver.solve(
            game.position(),
            game.rules().into(),
            MateGoal::Any,
            0,
            NonZeroU32::new(max_ply).unwrap(),
            &stop,
            &ZeroClock,
        )
    };

    assert_eq!(solve(8_192).unwrap().reason(), Some(MateReason::NodeBudget));
    assert_eq!(
        solve(8_193).unwrap_err(),
        MateSolveError::MaxPlyExceeded { max_ply: 8_193 }
    );
}

#[test]
fn article_20_root_requires_one_or_two_defending_royals() {
    let black_king = PieceCode::new(Color::Black, PieceKind::King).unwrap();
    let white_king = PieceCode::new(Color::White, PieceKind::King).unwrap();
    let white_prince = PieceCode::new_promoted(Color::White, PieceKind::CrownPrince).unwrap();
    let pieces = [
        (sq(4, 4), black_king),
        (sq(7, 7), white_king),
        (sq(8, 8), white_prince),
        (sq(9, 9), white_prince),
    ];
    let root = |attacker, piece_count| {
        Game::from_position(
            Rules::JCSA,
            position_from_codes(attacker, &pieces[..piece_count]),
        )
    };
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let mut solve = |game: &Game, stopped| {
        solver.solve(
            game.position(),
            game.rules().into(),
            MateGoal::Any,
            0,
            NonZeroU32::MIN,
            &AtomicBool::new(stopped),
            &ZeroClock,
        )
    };
    for (attacker, piece_count) in [(Color::Black, 2), (Color::Black, 3), (Color::White, 3)] {
        assert_eq!(
            solve(&root(attacker, piece_count), false).unwrap().reason(),
            Some(MateReason::NodeBudget),
            "{attacker:?}, {piece_count} pieces"
        );
    }
    assert_eq!(
        solve(&root(Color::Black, 1), true).map(|_| ()),
        Err(MateSolveError::InvalidDefenderRoyals { count: 0 }),
    );
    let error = solve(&root(Color::Black, 4), true).unwrap_err();
    assert_eq!(error, MateSolveError::InvalidDefenderRoyals { count: 3 });
    let message = error.to_string();
    assert!(
        message.contains("one or two") && message.contains('3'),
        "{message}"
    );
    assert!(!message.contains("exactly one"), "{message}");
}

#[test]
fn article_21_1_attacker_without_a_royal_mates_through_a_defender_reply() {
    // 攻め方の王駒を置かない詰め中将棋の図。奔王が1筋3段目から王手し、玉将の唯一の逃げ場の
    // 2筋1段目に対して1筋2段目の奔王で詰める3手詰であり、1手詰はない。
    // 受け方が着手しても、取られた王駒がないので受け方の勝ちにはならない（第21条第1項）。
    let rules = Rules::JCSA;
    let position = minase_core::notation::sfen::parse_extended_sfen(
        "11k/8GR2/7Q4/12/12/12/12/12/12/12/12/12 b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let game = Game::from_position(rules, position);
    assert_eq!(game.position().royal_pieces(Color::Black).popcount(), 0);
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Any,
            10_000,
            NonZeroU32::new(MAX_PLY).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::Mate);
    assert!(result.moves().len() >= 3);
    assert_checking_win(&game, Color::Black, result.moves());
}

fn blocked_attacker(defender_has_king: bool) -> Game {
    // 先手王の周囲3升は自駒で埋まり、歩と香の前にも自駒があるか盤端である。
    let pieces = [
        (sq(0, 11), Color::Black, PieceKind::King),
        (sq(1, 11), Color::Black, PieceKind::Pawn),
        (sq(0, 10), Color::Black, PieceKind::Lance),
        (sq(1, 10), Color::Black, PieceKind::Lance),
        (sq(10, 1), Color::White, PieceKind::King),
    ];
    let piece_count = 4 + usize::from(defender_has_king);
    Game::from_position(Rules::JCSA, position(Color::Black, &pieces[..piece_count]))
}

#[test]
fn article_23_root_rejects_a_blocked_attacker() {
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let game = blocked_attacker(true);
    assert_eq!(
        solver
            .solve(
                game.position(),
                game.rules().into(),
                MateGoal::Any,
                0,
                NonZeroU32::MIN,
                &AtomicBool::new(true),
                &ZeroClock,
            )
            .map(|_| ()),
        Err(MateSolveError::NoLegalMoves)
    );
}

#[test]
fn pre_stopped_search_keeps_zero_visits_and_reports_elapsed_duration() {
    struct SteppingClock(AtomicBool);

    impl SearchClock for SteppingClock {
        fn elapsed(&self) -> Duration {
            let first = !self.0.swap(true, Ordering::Relaxed);
            Duration::from_millis(if first { 40 } else { 47 })
        }
    }

    let game = mate_fixture(CAPTURE_IN_ONE, E2);
    let clock = SteppingClock(AtomicBool::new(false));
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Any,
            100,
            NonZeroU32::MIN,
            &AtomicBool::new(true),
            &clock,
        )
        .unwrap();
    assert_eq!(result.reason(), Some(MateReason::Stopped));
    assert_eq!(result.stats().visits(), 0);
    assert_eq!(result.stats().total_duration(), Duration::from_millis(7));
}

#[test]
fn solve_duration_includes_time_spent_accepting_a_conclusion() {
    use crate::search::clock::test_support::ManualClock;

    let game = mate_fixture(CAPTURE_IN_ONE, E2);
    let clock = ManualClock::new(Duration::from_millis(40));
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            100,
            NonZeroU32::MIN,
            &AtomicBool::new(false),
            &clock,
            None,
            Some(&mut |_| clock.set(Duration::from_millis(47))),
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::Mate);
    assert_eq!(result.stats().total_duration(), Duration::from_millis(7));
}

#[test]
fn article_21_1_capture_must_take_the_last_royal() {
    let king_square = sq(4, 7);
    let board = position(
        Color::Black,
        &[
            (sq(4, 4), Color::Black, PieceKind::Rook),
            (king_square, Color::White, PieceKind::King),
        ],
    );
    let capture = Move {
        from: sq(4, 4),
        to: king_square,
        mid: None,
        promote: false,
    };
    assert!(captures_last_royal(&board, capture));
    assert!(!captured_last_royal(&board, [None, None]));

    let no_defender = position(Color::Black, &[(sq(4, 4), Color::Black, PieceKind::King)]);
    assert!(!captures_all_royals(
        no_defender.royal_pieces(Color::White),
        0,
        [None, None]
    ));
}

#[test]
fn article_21_5_lion_takes_both_royals_in_one_move() {
    let king = sq(5, 6);
    let prince = sq(5, 7);
    let board = position_from_codes(
        Color::Black,
        &[
            (
                sq(5, 5),
                PieceCode::new(Color::Black, PieceKind::Lion).unwrap(),
            ),
            (king, PieceCode::new(Color::White, PieceKind::King).unwrap()),
            (
                prince,
                PieceCode::new(Color::White, PieceKind::DrunkElephant)
                    .unwrap()
                    .promote()
                    .unwrap(),
            ),
        ],
    );
    let leap = Move {
        from: sq(5, 5),
        to: prince,
        mid: None,
        promote: false,
    };
    assert!(!captures_last_royal(&board, leap));
    assert!(captures_last_royal(
        &board,
        Move {
            mid: Some(king),
            ..leap
        }
    ));
}

const CAPTURE_IN_ONE: &str = "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1";
const DETOUR: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1";
const E2: &str = "L0,P0,R1,E2";
const E1_E2: &str = "L0,P0,R1,E1,E2";
const DEFENDING_RETURN: &str = "5b3p1k/6M5/12/8K1V1/12/12/12/12/12/12/12/12 b - 1";
const RETURNING_DETOUR: &str = "6+d2vvk/12/11N/12/12/12/12/12/12/12/12/12 b - 1";
const TIED_FIVE_PLY: &str = "11k/12/12/8R1Q1/12/12/12/12/12/12/12/12 b - 1";
const SEVEN_PLY_RESTORE: &str = "11k/12/7RQ3/12/12/12/12/12/12/12/12/12 b - 1";

fn fixture_move(game: &Game, text: &str) -> Move {
    minase_core::notation::usi::parse(game.position(), text).unwrap()
}

fn fixture_step(game: &Game, text: &str) -> (Move, Game) {
    let mv = fixture_move(game, text);
    let mut after = game.clone();
    after.play(mv).unwrap();
    (mv, after)
}

// Select a witness with the independent bounded oracle. The verifier still has to replay
// it, including all replies at a universal node.
fn oracle_proposal(request: Research<'_>) -> (Claim, Option<Move>, bool) {
    let Research {
        position,
        rules,
        attacker,
        ply,
        max_ply,
        ..
    } = request;
    let game = Game::from_position(
        Rules {
            moves: rules.moves,
            repetition: minase_core::RepetitionRule::R1,
            e1: rules.e1,
            exhaustion: rules.exhaustion,
        },
        position.clone(),
    );
    let attacking = game.position().side_to_move() == attacker;
    let claim = if attacking {
        Claim::Proof
    } else {
        Claim::Disproof
    };
    let witness = game.legal_moves().into_iter().find(|&mv| {
        // Only nominate a candidate; verification replays it against the actual prefix.
        let mut child = oracle_line(&game);
        child.play_checking_move(attacker, mv).is_ok()
            && (child.shortest(attacker, max_ply - ply - 1).is_some() == attacking)
    });
    (claim, witness, false)
}

#[derive(Default)]
struct RestoreAdvice<'a> {
    attack_marker: Option<(&'a Game, Move, u32)>,
    nested_reply: Option<(&'a Game, Move)>,
}

impl Advice for RestoreAdvice<'_> {
    fn lookup(
        &mut self,
        position: &mut minase_core::Position,
        mv: Move,
        remaining_after_move: u32,
    ) -> Option<(Claim, u32)> {
        self.attack_marker
            .filter(|&(game, marker, height)| {
                &*position == game.position() && mv == marker && height <= remaining_after_move
            })
            .map(|(_, _, height)| (Claim::Proof, height))
    }

    fn research(
        &mut self,
        request: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        if let Some((game, reply)) = self.nested_reply
            && request.position == game.position()
        {
            return Some((Claim::Disproof, Some(reply), false));
        }
        Some(oracle_proposal(request))
    }
}

fn restore_fixture(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    root_move: Option<Move>,
    recorded: Vec<Move>,
    advice: RestoreAdvice<'_>,
    root_proposals: &[(&Game, Move)],
) -> Vec<Move> {
    restore_with_records(
        referee,
        query,
        RestoreGuide {
            root_move,
            recorded,
            ..RestoreGuide::default()
        },
        &mut ReuseTable::default(),
        advice,
        |request| {
            if let Some(&(_, mv)) = root_proposals
                .iter()
                .find(|&&(game, _)| request.position == game.position())
            {
                let claim = if request.position.side_to_move() == request.attacker {
                    Claim::Proof
                } else {
                    Claim::Disproof
                };
                Ok((claim, Some(mv), false))
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap()
}

fn restore_with_records(
    referee: &mut MateReferee,
    query: InternalQuery<'_>,
    guide: RestoreGuide<'_>,
    reuse: &mut ReuseTable,
    mut advice: RestoreAdvice<'_>,
    mut propose: impl FnMut(Research<'_>) -> Result<(Claim, Option<Move>, bool), MateReason>,
) -> Result<Vec<Move>, MateReason> {
    let stop = AtomicBool::new(false);
    restore_line(
        referee,
        query,
        guide,
        reuse,
        &mut Work {
            limit: 8_192,
            ..internal_work(&stop)
        },
        &mut advice,
        |_, request, _| propose(request),
    )
}

fn seven_ply_prefix() -> (Game, [(Move, Game); 3]) {
    let game = internal_fixture(SEVEN_PLY_RESTORE);
    let (m0, g1) = fixture_step(&game, "4c6a");
    let (reply1, g2) = fixture_step(&g1, "1a2b");
    let (m2, g3) = fixture_step(&g2, "6a7b");
    (game, [(m0, g1), (reply1, g2), (m2, g3)])
}

fn restore_proof(
    referee: &mut MateReferee,
    limit: u32,
    mv: Move,
    reuse: &mut ReuseTable,
) -> Vec<Move> {
    let stop = AtomicBool::new(false);
    let answer = query_internal(
        referee,
        internal_query(limit),
        reuse,
        &mut Work {
            limit: 8_192,
            ..internal_work(&stop)
        },
        &mut RestoreAdvice::default(),
        |_, _, _| Ok((Claim::Proof, Some(mv), false)),
    );
    match answer {
        InternalAnswer::Mate {
            upper_bound_line, ..
        } => upper_bound_line,
        _ => panic!("the proposed attack must pass verification"),
    }
}

fn assert_restored_plies(game: &Game, line: &[Move], plies: u32) {
    assert_eq!(
        reference::line_remaining_plies(&oracle_line(game), Color::Black, line, plies).unwrap(),
        (0..=plies).rev().map(Some).collect::<Vec<_>>()
    );
}

#[test]
fn restore_keeps_verified_attack_records_across_a_disproof_and_reply_divergence() {
    let (game, [(m0, g1), (reply, _), _]) = seven_ply_prefix();
    let mut reuse = ReuseTable::with_max_entries(512).unwrap();
    let mut referee = referee(&game);
    let upper = restore_proof(&mut referee, 7, m0, &mut reuse);
    let alternate = if upper[1] == reply {
        fixture_move(&g1, "1a1b")
    } else {
        reply
    };
    let line = restore_with_records(
        &mut referee,
        internal_query(7),
        RestoreGuide {
            root_move: Some(m0),
            upper_bound_line: Some(&upper),
            ..RestoreGuide::default()
        },
        &mut reuse,
        RestoreAdvice::default(),
        |request| {
            if request.position.side_to_move() == Color::Black {
                Err(MateReason::NodeBudget)
            } else if request.position == g1.position() {
                Ok((Claim::Disproof, Some(alternate), false))
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap();
    assert_eq!(line[1], alternate);
    assert_restored_plies(&game, &line, 7);
}

#[test]
fn restore_finishes_with_an_unrecorded_royal_capture_without_requerying() {
    let game = internal_fixture("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let capture = fixture_move(&game, "1b1a");
    let mut reuse = ReuseTable::with_max_entries(1).unwrap();

    let line = restore_with_records(
        &mut referee(&game),
        internal_query(1),
        RestoreGuide::default(),
        &mut reuse,
        RestoreAdvice::default(),
        |_| panic!("restoration must not requery a final royal capture"),
    )
    .unwrap();

    assert_eq!(line, [capture]);
}

#[test]
fn restore_tracks_only_an_exact_length_upper_line_without_records() {
    let game = internal_fixture(SEVEN_PLY_RESTORE);
    let first = fixture_move(&game, "4c6a");
    let mut reuse = ReuseTable::default();
    let mut referee = referee(&game);
    let upper = restore_proof(&mut referee, 7, first, &mut reuse);
    let line = restore_with_records(
        &mut referee,
        internal_query(7),
        RestoreGuide {
            root_move: Some(first),
            recorded: vec![first, upper[1]],
            upper_bound_line: Some(&upper),
        },
        &mut reuse,
        RestoreAdvice::default(),
        |request| {
            if request.max_ply == 5 && request.position.side_to_move() == Color::Black {
                Err(MateReason::NodeBudget)
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap();
    assert_eq!(line[2], upper[2], "first attack in the retained suffix");
    assert_restored_plies(&game, &line, 7);

    assert_eq!(shortest_mate_plies(&game, Color::Black, 1), None);
    let too_long = restore_with_records(
        &mut referee,
        internal_query(1),
        RestoreGuide {
            upper_bound_line: Some(&upper),
            ..RestoreGuide::default()
        },
        &mut reuse,
        RestoreAdvice::default(),
        |_| Err(MateReason::NodeBudget),
    );
    assert_eq!(too_long, Err(MateReason::NodeBudget));
}

#[test]
fn restore_replaces_an_upper_line_after_a_different_reply() {
    let (game, [(first, g1), (reply, g2), (check, _)]) = seven_ply_prefix();
    let mut reuse = ReuseTable::default();
    let alternate = fixture_move(&g1, "1a1b");
    let mut after_alternate = referee_after(&game, &[first, alternate]);
    let (_, alternate_check, _) = oracle_proposal(Research::new(
        &after_alternate,
        Color::Black,
        0,
        5,
        true,
        true,
    ));
    let mut old = vec![first, alternate];
    old.extend(restore_proof(
        &mut after_alternate,
        5,
        alternate_check.unwrap(),
        &mut reuse,
    ));
    let fresh = restore_proof(
        &mut referee_after(&game, &[first, reply]),
        5,
        check,
        &mut reuse,
    );
    let line = restore_with_records(
        &mut referee(&game),
        internal_query(7),
        RestoreGuide {
            root_move: Some(first),
            recorded: vec![first, reply, check, fresh[1]],
            upper_bound_line: Some(&old),
        },
        &mut reuse,
        RestoreAdvice::default(),
        |request| {
            if request.position == g2.position() {
                Ok((Claim::Proof, Some(check), false))
            } else if request.max_ply == 3 && request.position.side_to_move() == Color::Black {
                Err(MateReason::NodeBudget)
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap();
    assert_eq!(line[2..5], fresh[..3]);
    assert_restored_plies(&game, &line, 7);
}

#[test]
fn restore_rejects_a_record_with_excess_height() {
    let (game, [(first, _), (reply, g2), (check, _)]) = seven_ply_prefix();
    let unrelated = fixture_move(&g2, "6a6b");
    let mut reuse = ReuseTable::with_max_entries(1).unwrap();
    reuse.insert(search_key(g2.position()), g2.position(), 6, Some(unrelated));
    let line = restore_with_records(
        &mut referee(&game),
        internal_query(7),
        RestoreGuide {
            root_move: Some(first),
            recorded: vec![first, reply],
            upper_bound_line: None,
        },
        &mut reuse,
        RestoreAdvice::default(),
        |request| {
            if request.position == g2.position() {
                Ok((Claim::Proof, Some(check), false))
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap();
    assert_eq!(line[2], check);
    assert_restored_plies(&game, &line, 7);
}

#[test]
fn article_21_3_restore_prefers_an_escaping_reply_at_two_plies_even_with_an_upper_line() {
    let game = mate_fixture(TIED_FIVE_PLY, E2);
    let (first, g1) = fixture_step(&game, "2d3c");
    let (reply, g2) = fixture_step(&g1, "1a1b");
    let (check, defender) = fixture_step(&g2, "4d1d");
    let leaves_check = fixture_move(&defender, "1b2c");
    let escape = fixture_move(&defender, "1b2a");
    let mut reuse = ReuseTable::default();
    let (_, ignored) = fixture_step(&defender, "1b2c");
    let capture = ignored
        .legal_moves()
        .into_iter()
        .find(|&mv| captures_last_royal(ignored.position(), mv))
        .unwrap();
    let upper = [first, reply, check, leaves_check, capture];
    let line = restore_with_records(
        &mut referee(&game),
        internal_query(5),
        RestoreGuide {
            root_move: Some(first),
            recorded: upper.to_vec(),
            upper_bound_line: Some(&upper),
        },
        &mut reuse,
        RestoreAdvice::default(),
        |request| {
            if request.position == defender.position() {
                Ok((Claim::Disproof, Some(leaves_check), false))
            } else if request.position == g2.position() {
                Err(MateReason::NodeBudget)
            } else {
                Ok(oracle_proposal(request))
            }
        },
    )
    .unwrap();
    assert_eq!(line[3], escape);
    assert_restored_plies(&game, &line, 5);
}

#[test]
fn article_32_e1_solve_restores_the_shortest_line_with_or_without_e1() {
    let mut solver = MateSolver::with_entry_count(4096).unwrap();
    for rules in [E2, E1_E2] {
        let game = mate_fixture(DETOUR, rules);
        let result = solver
            .solve(
                game.position(),
                game.rules().into(),
                MateGoal::Shortest,
                8_192,
                NonZeroU32::new(5).unwrap(),
                &AtomicBool::new(false),
                &ZeroClock,
            )
            .unwrap();
        let plies = shortest_mate_plies(&game, Color::Black, 5).unwrap();
        assert_oracle_main_line(&game, &result, plies);
    }
}

#[test]
fn restore_uses_the_recorded_reply_over_an_equally_long_proposed_reply() {
    let (game, [(m0, g1), (reply_line, g2), (m2, _)]) = seven_ply_prefix();
    let (reply_query, after_queried_reply) = fixture_step(&g1, "1a1b");
    for child in [&g2, &after_queried_reply] {
        assert_eq!(shortest_mate_plies(child, Color::Black, 5), Some(5));
    }

    let line = restore_fixture(
        &mut referee(&game),
        internal_query(7),
        Some(m0),
        vec![m0, reply_line, m2],
        RestoreAdvice::default(),
        &[(&g1, reply_query), (&g2, m2)],
    );

    assert_eq!(line[1], reply_line);
}

#[test]
fn restore_queries_the_reply_after_the_attack_diverges_or_the_record_ends() {
    let (game, [(m0, _), (reply1, g2), (m2, g3)]) = seven_ply_prefix();
    // Both checks allow the same two longest replies, so replaying the stale
    // reply would be legal even after the attack changes.
    let stale_marker = fixture_move(&g2, "6a6b");
    let stale_reply = fixture_move(&g3, "2b3a");
    let queried_reply = fixture_move(&g3, "2b2a");

    for recorded in [
        vec![m0, reply1, stale_marker, stale_reply],
        vec![m0, reply1],
    ] {
        let line = restore_fixture(
            &mut referee(&game),
            internal_query(7),
            Some(m0),
            recorded,
            RestoreAdvice::default(),
            &[(&g2, m2), (&g3, queried_reply)],
        );
        assert_eq!(&line[..4], &[m0, reply1, m2, queried_reply]);
    }
}

#[test]
fn restore_uses_a_reply_recorded_by_an_intermediate_disproof_query() {
    let (game, [(m0, g1), (reply1, g2), (m2, g3)]) = seven_ply_prefix();
    let recorded_reply = fixture_move(&g3, "2b3a");
    let queried_reply = fixture_move(&g3, "2b2a");
    let line = restore_fixture(
        &mut referee(&game),
        internal_query(7),
        Some(m0),
        vec![],
        RestoreAdvice {
            attack_marker: Some((&g2, m2, 4)),
            nested_reply: Some((&g3, recorded_reply)),
        },
        &[(&g1, reply1), (&g2, m2), (&g3, queried_reply)],
    );

    assert_eq!(&line[..4], &[m0, reply1, m2, recorded_reply]);
}

#[test]
fn articles_21_3_and_22_restore_uses_the_record_at_three_plies_but_not_at_two_or_one() {
    let game = mate_fixture(TIED_FIVE_PLY, E2);
    let (m0, g1) = fixture_step(&game, "2d3c");
    let (reply1, g2) = fixture_step(&g1, "1a1b");
    let (m2, g3) = fixture_step(&g2, "4d1d");
    let ignores_check = fixture_move(&g3, "1b2c");
    let escapes_check = fixture_move(&g3, "1b2a");
    let line = restore_fixture(
        &mut referee(&game),
        internal_query(5),
        Some(m0),
        vec![m0, reply1, m2, ignores_check],
        RestoreAdvice::default(),
        &[
            (&g1, fixture_move(&g1, "1a2a")),
            (&g2, m2),
            (&g3, ignores_check),
        ],
    );
    assert_eq!(&line[..4], &[m0, reply1, m2, escapes_check]);

    // Promoting the interposing pawn also delays exhaustion until the defender's
    // fourth-ply capture. It supplies a distinct witness for a three-ply query.
    let game = mate_fixture(
        "12/12/12/12/12/12/12/12/10B1/10pK/11L/10pk b - 1",
        "L0,P2,R1,E0,E1",
    );
    assert_eq!(shortest_mate_plies(&game, Color::Black, 4), Some(4));
    let (m0, g1) = fixture_step(&game, "2i3j");
    let (reply, g2) = fixture_step(&g1, "2j2k");
    let (queried_reply, after_queried_reply) = fixture_step(&g1, "2j2k+");
    for child in [&g2, &after_queried_reply] {
        assert_eq!(shortest_mate_plies(child, Color::Black, 2), Some(2));
    }
    let (m2, mut g3) = fixture_step(&g2, "3j2k");
    let first_legal = g3.legal_moves()[0];
    let other_legal = g3.legal_moves()[1];
    let line = restore_fixture(
        &mut referee(&game),
        internal_query(4),
        Some(m0),
        vec![m0, reply, m2, other_legal],
        RestoreAdvice::default(),
        &[(&g1, queried_reply), (&g2, m2)],
    );
    assert_eq!(line, [m0, reply, m2, first_legal]);
    assert_eq!(
        g3.play(line[3]).unwrap(),
        GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: minase_core::WinReason::PieceExhaustion,
        })
    );
}

#[test]
fn restore_cook_suffix_records_at_a_four_ply_query_limit() {
    // Two successive pawn interpositions delay the exhaustion finish to the
    // fifth ply. Promoting the second pawn delays the finish just as long.
    let game = mate_fixture(
        "12/12/12/12/12/12/12/12/8Bp2/10pK/11L/10pk w - 1",
        "L0,P2,R1,E0,E1",
    );
    assert_eq!(shortest_mate_plies(&game, Color::Black, 5), Some(5));
    let (first_reply, g1) = fixture_step(&game, "3i3j");
    let (check, g2) = fixture_step(&g1, "4i3j");
    let recorded_reply = fixture_move(&g2, "2j2k");
    let queried_reply = fixture_move(&g2, "2j2k+");

    let line = restore_fixture(
        &mut referee(&game),
        internal_query(5),
        None,
        vec![],
        RestoreAdvice {
            attack_marker: Some((&g1, check, 3)),
            nested_reply: Some((&g2, recorded_reply)),
        },
        &[(&game, first_reply), (&g1, check), (&g2, queried_reply)],
    );

    assert_eq!(&line[..3], &[first_reply, check, recorded_reply]);
}

fn shortest_result(game: &Game, entries: usize) -> MateResult {
    MateSolver::with_entry_count(entries)
        .unwrap()
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            8_192,
            NonZeroU32::new(9).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap()
}

fn assert_upper_bound(game: &Game, result: &MateResult, upper_bound: u32) {
    let line = result
        .upper_bound_moves()
        .expect("a verified upper-bound line");
    assert_eq!(line.len(), upper_bound as usize);
    if result.main_line() != MateMainLine::Restored {
        assert_eq!(result.moves(), line);
    }
    assert_eq!(result.upper_bound(), Some(upper_bound));
    assert_eq!(result.verified_status(), MateStatus::Mate);
    assert_eq!(result.reason(), None);
    assert_checking_win(game, game.position().side_to_move(), line);
}

fn assert_oracle_main_line(game: &Game, result: &MateResult, expected: u32) -> Game {
    assert_eq!(result.main_line(), MateMainLine::Restored, "{result:?}");
    assert_eq!(
        reference::line_remaining_plies(
            &oracle_line(game),
            game.position().side_to_move(),
            result.moves(),
            expected,
        )
        .unwrap(),
        (0..=expected).rev().map(Some).collect::<Vec<_>>()
    );
    let mut replay = game.clone();
    for &mv in result.moves() {
        replay.play(mv).unwrap();
    }
    replay
}

fn assert_oracle_shortest(game: &Game, expected: u32) {
    assert_eq!(
        shortest_mate_plies(game, game.position().side_to_move(), expected),
        Some(expected),
    );
    for entries in [1, 16] {
        let result = shortest_result(game, entries);
        assert_eq!(
            result.shortest(),
            MateShortest::Exact(expected),
            "{entries} entries: {result:?}"
        );
        assert_eq!(result.stats().contradictions(), 0);
        assert_upper_bound(game, &result, expected);
        assert_oracle_main_line(game, &result, expected);
    }
}

fn assert_oracle_long_main_line(game: &Game, expected: u32) {
    let attacker = game.position().side_to_move();
    assert_eq!(
        shortest_mate_plies(game, attacker, expected),
        Some(expected)
    );
    for entries in [1, 16] {
        let mut solver = MateSolver::with_entry_count(entries).unwrap();
        for goal in [MateGoal::Shortest, cook_goal(0, false)] {
            let result = solver
                .solve(
                    game.position(),
                    game.rules().into(),
                    goal,
                    8_192,
                    NonZeroU32::new(9).unwrap(),
                    &AtomicBool::new(false),
                    &ZeroClock,
                )
                .unwrap();
            assert_eq!(
                result.shortest(),
                MateShortest::Exact(expected),
                "{entries} entries, {goal:?}: {result:?}"
            );
            assert_eq!(result.stats().contradictions(), 0);
            let finish = assert_oracle_main_line(game, &result, expected);
            assert!(
                matches!(finish.result(), Some(GameResult::Win { winner, .. }) if winner == attacker)
            );
        }
    }
}

#[test]
fn shortest_main_line_stays_optimal_with_multiple_longest_replies() {
    let game = mate_fixture(TIED_FIVE_PLY, E2);
    let (_, checked) = fixture_step(&game, "2d3c");
    assert_eq!(shortest_mate_plies(&checked, Color::Black, 4), Some(4));
    for reply in ["1a1b", "1a2a"] {
        let (_, child) = fixture_step(&checked, reply);
        assert_eq!(shortest_mate_plies(&child, Color::Black, 3), Some(3));
    }
    assert_oracle_long_main_line(&game, 5);
}

#[test]
fn article_34_five_ply_main_line_stays_optimal_despite_a_returning_checking_detour() {
    let game = mate_fixture("11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1", E2);
    let mut line = oracle_line(&game);
    let mut tip = game.clone();
    for text in ["5d5a", "1a2b", "5a5b", "2b1a"] {
        let mv = fixture_move(&tip, text);
        line.play_checking_move(Color::Black, mv).unwrap();
        tip.play(mv).unwrap();
    }
    let returns = fixture_move(&tip, "5b5a");
    assert_eq!(
        line.play_checking_move(Color::Black, returns),
        Err(reference::LineError::Recurrence(returns))
    );
    assert_oracle_long_main_line(&game, 5);
}

#[test]
fn articles_21_5_and_22_1_shortest_mate_counts_dual_capture_and_defender_adjudication() {
    assert_oracle_shortest(
        &internal_fixture("11k/11+e/10N1/12/12/12/12/12/12/12/12/K11 b - 1"),
        1,
    );
    let game = mate_fixture(
        "12/12/12/12/12/12/12/12/12/9B1K/10pL/10pk b - 1",
        "L0,P0,R1,E0,E1",
    );
    assert_oracle_shortest(&game, 2);
    let result = shortest_result(&game, 1);
    let mut replay = game;
    replay.play(result.moves()[0]).unwrap();
    assert_eq!(replay.position().side_to_move(), Color::White);
    assert_eq!(result.moves().last(), replay.legal_moves().first());
    assert!(matches!(
        replay.play(result.moves()[1]).unwrap(),
        minase_core::GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: minase_core::WinReason::PieceExhaustion
        })
    ));
}

#[test]
fn article_22_1_a_shorter_win_omitted_by_the_core_leaves_only_a_verified_upper_bound() {
    let game = mate_fixture(
        "K11/12/12/12/12/12/12/12/12/9B2/10pL/10pk b - 1",
        "L0,P0,R1,E0,E1",
    );
    assert_eq!(shortest_mate_plies(&game, Color::Black, 2), Some(2));
    for entries in [1, 16] {
        let result = shortest_result(&game, entries);
        assert_upper_bound(&game, &result, 3);
        assert_eq!(
            result.shortest(),
            MateShortest::UpperBound(MateReason::ApproxImmediateWin)
        );
        assert_eq!(result.stats().contradictions(), 0);
    }
}

#[test]
fn shortest_clears_bounds_between_solves_but_any_leaves_them_untouched() {
    use lower_bound::Guarantee;

    // 2c1c mates without E1. Under E1 it merely checks: White gets a reply
    // before Black can capture the king. So a bound from E1 cannot be reused.
    let game = mate_fixture("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1", E2);
    let position = game.position();
    let rules = MateRules::from(game.rules());
    let max_ply = NonZeroU32::new(3).unwrap();
    let stop = AtomicBool::new(false);
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    solver.lower_bound = LowerBoundTable::for_test(16, 64);

    let solve = |solver: &mut MateSolver, goal| {
        solver
            .solve(position, rules, goal, 256, max_ply, &stop, &ZeroClock)
            .unwrap()
    };
    assert_upper_bound(&game, &solve(&mut solver, MateGoal::Any), 1);
    assert!(solver.lower_bound.is_empty_for_test());
    assert!(solver.lower_bound.is_untouched_for_test());

    let mut referee = MateReferee::new(position, MateRules { e1: true, ..rules });
    let check = fixture_move(&game, "2c1c");
    let (status, undo) = referee.play(check).unwrap();
    assert_eq!(status, Status::Ongoing);
    let checked = referee.position().clone();
    referee.unplay(undo);
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, rules.moves);
    let mut reuse = ReuseTable::default();
    let mut work = internal_work(&stop);
    assert_eq!(
        query_bounded(
            &mut referee,
            internal_query(2),
            VerifyTables {
                reuse: &mut reuse,
                lower_bound: Some(&mut solver.lower_bound),
            },
            &mut work,
            &mut adviser,
        ),
        InternalAnswer::NoMate {
            reply: None,
            line: vec![],
        }
    );
    let key = search_key(&checked);
    let bound = Some(Guarantee::Finite(1));
    assert_eq!(solver.lower_bound.lookup(key, &checked), bound);

    assert_upper_bound(&game, &solve(&mut solver, MateGoal::Any), 1);
    assert_eq!(solver.lower_bound.lookup(key, &checked), bound);

    // A verified one-ply win needs no bounded query for tightening or
    // restoration. No inserts can evict the E1 record on this solve.
    let shortest = solve(&mut solver, MateGoal::Shortest);
    assert_eq!(shortest.shortest(), MateShortest::Exact(1));
    assert_oracle_main_line(&game, &shortest, 1);
    assert_eq!(solver.lower_bound.lookup(key, &checked), None);
}

#[test]
fn shortest_stage_seeds_only_recorded_verified_subtrees() {
    use tt::Record;

    let game = internal_fixture("11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1");
    let mut solver = MateSolver::with_entry_count(32).unwrap();
    solver.reuse = ReuseTable::with_max_entries(8).unwrap();
    let stop = AtomicBool::new(false);
    let result = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            256,
            NonZeroU32::new(3).unwrap(),
            &stop,
            &ZeroClock,
            Some(&mut |progress| {
                assert_eq!(progress.stage(), Some((MateStage::Exists, 3)));
                stop.store(true, Ordering::Relaxed);
            }),
            None,
        )
        .unwrap();
    assert_upper_bound(&game, &result, 3);
    let mut checked = game.clone();
    checked.play(result.moves()[0]).unwrap();
    assert_eq!(
        solver
            .table
            .lookup_bounded(search_key(checked.position()), 2),
        Some((Record::solved(Claim::Proof, 2), false)),
    );
    let capture_frame = checked
        .legal_moves()
        .into_iter()
        .find_map(|reply| {
            let mut branch = checked.clone();
            (branch.play(reply) == Ok(GameStatus::Ongoing) && branch.can_capture_last_royal())
                .then_some(branch)
        })
        .expect("an E1 reply leaves the last royal en prise");
    assert_eq!(
        solver
            .table
            .lookup_bounded(search_key(capture_frame.position()), 1),
        None,
    );
    assert_eq!(solver.table.lookup(search_key(game.position())), None);
}

#[test]
fn verified_bound_can_be_reused_when_restoring_another_prefix() {
    let (game, [(m0, g1), (reply1, g2), (m2, g3)]) = seven_ply_prefix();
    let reply = fixture_move(&g3, "2b3a");
    let mut solver = MateSolver::with_entry_count(256).unwrap();
    let stop = AtomicBool::new(false);
    let mut fresh = referee(&g3);
    let table = &mut solver.lower_bound;
    let mut work = Work {
        limit: 8_192,
        ..internal_work(&stop)
    };
    let propose = |_: &mut RestoreAdvice<'_>, request: Research<'_>, _: &mut Work<'_, '_, '_>| {
        if request.position == g3.position() {
            Ok((Claim::Disproof, Some(reply), false))
        } else if request.position == g1.position() {
            Ok((Claim::Disproof, Some(reply1), false))
        } else if request.position == g2.position() {
            Ok((Claim::Proof, Some(m2), false))
        } else {
            Ok(oracle_proposal(request))
        }
    };
    let seed = query_internal(
        &mut fresh,
        internal_query(3),
        VerifyTables {
            reuse: &mut ReuseTable::default(),
            lower_bound: Some(table),
        },
        &mut work,
        &mut RestoreAdvice::default(),
        propose,
    );
    assert!(matches!(seed, InternalAnswer::NoMate { reply: Some(found), .. } if found == reply));
    let child = fixture_step(&g3, "2b3a").1;
    let key = tt::search_key(child.position());
    let registered = table.lookup(key, child.position());
    assert_eq!(registered, Some(lower_bound::Guarantee::Finite(2)));

    let restore = |table: &mut LowerBoundTable| {
        let mut work = Work {
            limit: 8_192,
            ..internal_work(&stop)
        };
        let line = restore_line(
            &mut referee(&game),
            internal_query(7),
            RestoreGuide {
                root_move: Some(m0),
                recorded: vec![m0, reply1],
                ..RestoreGuide::default()
            },
            VerifyTables {
                reuse: &mut ReuseTable::default(),
                lower_bound: Some(table),
            },
            &mut work,
            &mut RestoreAdvice::default(),
            propose,
        )
        .unwrap();
        assert_restored_plies(&game, &line, 7);
        work.stats.reuses()
    };
    // Compare two otherwise identical restorations with only this record changed.
    table.clear();
    table.insert(key, child.position(), registered.unwrap());
    let with_bound = restore(table);
    table.clear();
    let without_bound = restore(table);
    assert!(
        with_bound > without_bound,
        "reuses with the verified bound: {with_bound}, without it: {without_bound}"
    );
}

#[test]
fn verified_bound_can_be_reused_when_checking_an_alternative() {
    let game = mate_fixture(DETOUR, E2);
    let result = shortest_result(&game, 256);
    assert_oracle_main_line(&game, &result, 3);

    let generator = MoveGenerator::new(game.rules().moves);
    let mut checks = CheckContext::default();
    let alternative = game
        .legal_moves()
        .into_iter()
        .filter(|&mv| mv != result.moves()[0])
        .find(|&mv| checks.gives_check(game.position(), &generator, mv))
        .expect("the first alternative check");
    let mut checked = game.clone();
    assert_eq!(checked.play(alternative), Ok(GameStatus::Ongoing));
    assert!(!reference::mates_within(
        checked.position(),
        checked.rules().into(),
        Color::Black,
        2
    ));
    let mut fresh = referee(&checked);
    let stop = AtomicBool::new(false);
    let mut solver = MateSolver::with_entry_count(256).unwrap();
    let mut adviser = Dfpn::new(&mut solver.table, Color::Black, game.rules().moves);
    let mut work = Work {
        limit: 8_192,
        ..internal_work(&stop)
    };
    let table = &mut solver.lower_bound;
    let seed = query_bounded(
        &mut fresh,
        internal_query(2),
        VerifyTables {
            reuse: &mut ReuseTable::default(),
            lower_bound: Some(table),
        },
        &mut work,
        &mut adviser,
    );
    let InternalAnswer::NoMate {
        reply: Some(reply), ..
    } = seed
    else {
        panic!("expected a disproof with a defending reply, got {seed:?}");
    };
    assert_eq!(checked.play(reply), Ok(GameStatus::Ongoing));
    let key = tt::search_key(checked.position());
    let registered = table.lookup(key, checked.position());
    assert!(
        registered >= Some(lower_bound::Guarantee::Finite(1)),
        "expected a bound for the verified reply, got {registered:?}"
    );

    let check = |table: &mut LowerBoundTable| {
        let mut tt = Table::new(256).unwrap();
        let mut adviser = Dfpn::new(&mut tt, Color::Black, game.rules().moves);
        let mut work = Work {
            limit: 8_192,
            ..internal_work(&stop)
        };
        let cook = check_cooks(
            &mut referee(&game),
            internal_query(3),
            result.moves(),
            MateCookScope::default(),
            3,
            VerifyTables {
                reuse: &mut ReuseTable::default(),
                lower_bound: Some(table),
            },
            &mut work,
            &mut adviser,
        );
        (cook, work.stats.reuses())
    };
    table.clear();
    table.insert(key, checked.position(), registered.unwrap());
    let (cook, with_bound) = check(table);
    table.clear();
    let (uncached_cook, without_bound) = check(table);
    assert_eq!(cook, uncached_cook);
    assert!(
        with_bound > without_bound,
        "reuses with the verified bound: {with_bound}, without it: {without_bound}"
    );
    let expected = reference::cooks(&oracle_line(&game), result.moves(), 0, false).unwrap();
    let agrees_with_reference = match &cook {
        MateCook::Found(found) => expected.iter().any(|branch| {
            branch.ply == found.ply()
                && branch.mv == found.alternative()
                && branch.plies == found.plies()
        }),
        MateCook::None { .. } => expected.is_empty(),
        _ => false,
    };
    assert!(
        agrees_with_reference,
        "cook {cook:?}, reference {expected:?}"
    );
}

#[test]
fn article_34_shortest_mate_can_be_found_despite_a_checking_detour() {
    let game = mate_fixture(DETOUR, E2);
    let mut line = oracle_line(&game);
    let returns = ["2d1d", "1a2a", "1d2d", "2a1a"];
    let mut tip = game.clone();
    for text in &returns[..3] {
        let mv = fixture_move(&tip, text);
        line.play_checking_move(Color::Black, mv).unwrap();
        tip.play(mv).unwrap();
    }
    let mv = fixture_move(&tip, returns[3]);
    assert_eq!(
        line.play_checking_move(Color::Black, mv),
        Err(reference::LineError::Recurrence(mv))
    );
    assert_oracle_shortest(&game, 3);
}

#[test]
fn article_34_solver_verifies_a_no_mate_that_depends_on_the_defenders_return() {
    // The vertical mover checks from alternating files. The side mover covers
    // rank b, the pawn blocks 3a, and the bishop pins the side mover to the king.
    // Advancing the vertical mover to rank a instead lets White take it.
    let game = internal_fixture(DEFENDING_RETURN);
    let mut line = oracle_line(&game);
    let mut tip = game.clone();
    for text in ["2d1d", "1a2a", "1d2d"] {
        let mv = fixture_move(&tip, text);
        line.play_checking_move(Color::Black, mv).unwrap();
        tip.play(mv).unwrap();
    }
    let returns = fixture_move(&tip, "2a1a");
    assert_eq!(
        line.play_checking_move(Color::Black, returns),
        Err(reference::LineError::Recurrence(returns))
    );

    let rules = game.rules().into();
    let max_ply = NonZeroU32::new(7).unwrap();
    assert_eq!(
        reference::search(game.position(), rules, max_ply)
            .unwrap()
            .0,
        reference::Reference::Disproved
    );
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve(
            game.position(),
            rules,
            MateGoal::Any,
            2_000,
            max_ply,
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::NoMate, "{result:?}");
    assert_eq!(result.stats().contradictions(), 0);
}

#[test]
fn article_34_solver_disproof_query_accepts_the_return_at_the_limit() {
    let game = internal_fixture("11k/12/12/10R1/12/12/12/12/12/12/12/K11 b - 1");
    let mut oracle = oracle_line(&game);
    let mut referee = referee(&game);
    for text in ["2d1d", "1a2a", "1d2d"] {
        let mv = minase_core::notation::usi::parse(referee.position(), text).unwrap();
        assert_eq!(referee.play(mv).unwrap().0, Status::Ongoing);
        oracle.play_checking_move(Color::Black, mv).unwrap();
    }
    let returns = minase_core::notation::usi::parse(referee.position(), "2a1a").unwrap();
    assert_eq!(
        oracle.play_checking_move(Color::Black, returns),
        Err(reference::LineError::Recurrence(returns))
    );
    let stop = AtomicBool::new(false);
    let mut work = internal_work(&stop);
    let answers = query_internal(
        &mut referee,
        internal_query(1),
        &mut ReuseTable::default(),
        &mut work,
        &mut NoAdvice,
        |_, _, _| Ok((Claim::Disproof, Some(returns), false)),
    );
    assert_eq!(
        answers,
        InternalAnswer::NoMate {
            reply: Some(returns),
            line: vec![],
        }
    );
    assert_eq!(work.stats.verifier_positions(), 1);
    assert_eq!(work.stats.contradictions(), 0);
}

#[test]
fn article_21_3_main_line_prefers_an_escape_when_two_plies_remain() {
    let three = mate_fixture(DETOUR, E2);
    let five = mate_fixture(TIED_FIVE_PLY, E2);
    for (game, plies) in [(three, 3), (five, 5)] {
        let result = shortest_result(&game, 1);
        let finish = assert_oracle_main_line(&game, &result, plies);
        assert!(matches!(
            finish.status(),
            GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::Mate,
            })
        ));
        let mut checked = game;
        for &mv in &result.moves()[..(plies - 2) as usize] {
            checked.play(mv).unwrap();
        }
        let mut ignored_check = checked.clone();
        ignored_check.play(checked.legal_moves()[0]).unwrap();
        assert!(ignored_check.can_capture_last_royal(), "{result:?}");
        checked.play(result.moves()[(plies - 2) as usize]).unwrap();
        assert!(!checked.can_capture_last_royal(), "{result:?}");
    }
}

#[test]
fn article_21_main_line_chooses_the_longest_reply_over_the_first_legal_reply() {
    let game = mate_fixture(FIVE_PLY_COOK, E2);
    let result = shortest_result(&game, 1);
    assert_oracle_main_line(&game, &result, 5);

    let mut checked = game;
    checked.play(result.moves()[0]).unwrap();
    let mut short = checked.clone();
    short.play(checked.legal_moves()[0]).unwrap();
    assert_eq!(shortest_mate_plies(&short, Color::Black, 3), Some(1));

    checked.play(result.moves()[1]).unwrap();
    assert_eq!(shortest_mate_plies(&checked, Color::Black, 3), Some(3));
}

#[test]
fn article_22_main_line_avoids_the_first_proofs_detour() {
    use minase_core::{GameStatus, MoveGenerator, WinReason, notation::usi};

    // Black has one active non-royal: the pawn on 8a cannot move and does not
    // count for exhaustion. Both king moves escape the first lion check.
    let game = mate_fixture(
        "4P7/12/12/12/12/12/3N8/1K10/12/12/2kp8/12 b - 1",
        "L0,P0,R1,E0,E1",
    );
    let mv = |game: &Game, text| usi::parse(game.position(), text).unwrap();
    let m0 = mv(&game, "9g11i");
    let mut checked = game.clone();
    assert_eq!(checked.play(m0).unwrap(), GameStatus::Ongoing);
    let (b, a) = (mv(&checked, "10k11l"), mv(&checked, "10k9l"));

    let mut after_b = checked.clone();
    assert_eq!(after_b.play(b).unwrap(), GameStatus::Ongoing);
    assert!(!after_b.can_capture_last_royal());
    assert_eq!(shortest_mate_plies(&after_b, Color::Black, 5), Some(1));

    let mut after_a = checked;
    assert_eq!(after_a.play(a).unwrap(), GameStatus::Ongoing);
    assert!(!after_a.can_capture_last_royal());
    assert_eq!(shortest_mate_plies(&after_a, Color::Black, 5), Some(3));

    // Taking the pawn gives check and wins on exhaustion against B. Against
    // A, the king could take the lion, so the same move starts the grace turn
    // instead of winning immediately.
    let mut fast = after_b.clone();
    assert_eq!(
        fast.play(mv(&after_b, "11i9k")).unwrap(),
        GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::PieceExhaustion,
        })
    );
    assert!(
        fast.position()
            .is_in_check(&MoveGenerator::new(game.rules().moves))
    );
    let mut grace = after_a.clone();
    assert_eq!(
        grace.play(mv(&after_a, "11i9k")).unwrap(),
        GameStatus::Ongoing
    );

    let mut solver = MateSolver::with_entry_count(16).unwrap();
    let stop = AtomicBool::new(false);
    let mut stages = Vec::new();
    let result = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            8_192,
            NonZeroU32::new(5).unwrap(),
            &stop,
            &ZeroClock,
            Some(&mut |progress| stages.push(progress.stage().unwrap())),
            None,
        )
        .unwrap();

    // There was no tightening: B comes from the first accepted proof. It
    // spends three plies on a separate check rather than taking the pawn.
    assert_eq!(
        stages,
        [
            (MateStage::Exists, 5),
            (MateStage::Shortest, 5),
            (MateStage::MainLine, 5)
        ]
    );
    assert_upper_bound(&game, &result, 5);
    let proof = result.upper_bound_moves().unwrap();
    assert_eq!(proof[..2], [m0, b]);
    assert_checking_win(&after_b, Color::Black, &proof[2..]);

    assert_eq!(result.shortest(), MateShortest::Exact(5));
    assert_eq!(result.moves()[..2], [m0, a]);
    assert_oracle_main_line(&game, &result, 5);
}

fn first_shortest_poll(solver: &mut MateSolver, game: &Game, max_ply: NonZeroU32) -> (u32, u64) {
    let stop = AtomicBool::new(false);
    let mut upper_bound = None;
    let result = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            8_192,
            max_ply,
            &stop,
            &ZeroClock,
            None,
            Some(&mut |height| {
                upper_bound = Some(height);
                stop.store(true, Ordering::Relaxed);
            }),
        )
        .unwrap();
    assert_eq!(result.reason(), Some(MateReason::Stopped));
    (
        upper_bound.expect("the first verification reached acceptance"),
        result.stats().visits(),
    )
}

#[test]
fn one_ply_upper_bound_is_polled_again_only_for_non_default_goals() {
    let game = internal_fixture(CAPTURE_IN_ONE);
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let (initial, budget) = first_shortest_poll(&mut solver, &game, NonZeroU32::MIN);
    assert_eq!(initial, 1);

    for (goal, stop_on_exact, expected, expected_polls) in [
        (MateGoal::Any, false, MateShortest::NotRequested, &[][..]),
        (
            MateGoal::Shortest,
            false,
            MateShortest::Exact(1),
            &[1, 1, 1][..],
        ),
        (
            MateGoal::Shortest,
            true,
            MateShortest::UpperBound(MateReason::Stopped),
            &[1, 1][..],
        ),
    ] {
        let stop = AtomicBool::new(false);
        let mut heights = Vec::new();
        let mut stages = Vec::new();
        let result = solver
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                goal,
                budget,
                NonZeroU32::MIN,
                &stop,
                &ZeroClock,
                Some(&mut |progress| stages.push((progress.stage(), progress.visits()))),
                Some(&mut |height| {
                    heights.push(height);
                    if stop_on_exact && heights.len() == 2 {
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
            )
            .unwrap();
        assert_eq!(heights, expected_polls);
        assert_eq!(result.shortest(), expected);
        let expected_stages = match (goal, stop_on_exact) {
            (MateGoal::Any, _) => &[][..],
            (MateGoal::Shortest, true) => &[MateStage::Exists][..],
            (MateGoal::Shortest, false) => {
                &[MateStage::Exists, MateStage::Shortest, MateStage::MainLine][..]
            }
            (MateGoal::ShortestAndCooks(_), _) => unreachable!("no cook goal in these cases"),
        };
        assert_eq!(
            stages,
            expected_stages
                .iter()
                .map(|&stage| (Some((stage, 1)), budget))
                .collect::<Vec<_>>()
        );
        assert_eq!(result.stats().visits(), budget);
        assert_upper_bound(&game, &result, 1);
    }
}

#[test]
fn budget_exhaustion_during_tightening_preserves_the_first_upper_bound() {
    let game = mate_fixture(DETOUR, E2);
    let mut solver = MateSolver::with_entry_count(16).unwrap();
    let stop = AtomicBool::new(false);
    let max_ply = NonZeroU32::new(9).unwrap();
    let (initial, existence_visits) = first_shortest_poll(&mut solver, &game, max_ply);
    assert!(
        initial > 3,
        "the initial proof of this fixture takes a detour"
    );
    let interrupted = solver
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            existence_visits + 1,
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(
        interrupted.shortest(),
        MateShortest::UpperBound(MateReason::NodeBudget)
    );
    assert_upper_bound(&game, &interrupted, initial);
    assert_eq!(interrupted.main_line(), MateMainLine::NotRequested);

    let mut stages = Vec::new();
    let complete = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            8_192,
            max_ply,
            &stop,
            &ZeroClock,
            Some(&mut |progress| {
                if let Some(stage) = progress.stage() {
                    stages.push((stage, progress.visits()));
                }
            }),
            None,
        )
        .unwrap();
    let &((_, tightened_bound), tightened_visits) = stages
        .iter()
        .find(|((stage, _), _)| *stage == MateStage::UpperBound)
        .expect("the initial detour is shortened");
    let &((_, 3), shortest_visits) = stages
        .iter()
        .find(|((stage, _), _)| *stage == MateStage::Shortest)
        .expect("the shortest mate is three plies")
    else {
        panic!("unexpected accepted stages: {stages:?}");
    };
    let after_tightening = solver
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            tightened_visits,
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    assert!(tightened_bound < initial);
    assert_upper_bound(&game, &after_tightening, tightened_bound);
    assert_eq!(
        after_tightening.shortest(),
        MateShortest::UpperBound(MateReason::NodeBudget)
    );
    assert_eq!(after_tightening.main_line(), MateMainLine::NotRequested);

    let after_shortest = solver
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            shortest_visits,
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    assert_upper_bound(&game, &after_shortest, 3);
    assert_eq!(
        complete.upper_bound_moves(),
        after_shortest.upper_bound_moves()
    );
    assert_eq!(after_shortest.shortest(), MateShortest::Exact(3));
    assert_eq!(
        after_shortest.main_line(),
        MateMainLine::UpperBound(MateReason::NodeBudget)
    );

    let exact_budget = solver
        .solve(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            complete.stats().visits(),
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(exact_budget.shortest(), MateShortest::Exact(3));
    assert_eq!(exact_budget.main_line(), MateMainLine::Restored);
    assert_upper_bound(&game, &exact_budget, 3);
}

#[test]
fn conclusion_poll_rejects_only_the_conclusion_it_stops() {
    use std::cell::{Cell, RefCell};

    let game = mate_fixture(DETOUR, E2);
    let mut solver = MateSolver::with_entry_count(16).unwrap();
    let max_ply = NonZeroU32::new(9).unwrap();
    // Stay below the first periodic poll so every poll concerns a conclusion.
    let budget = 4_095;
    let mut accepted = Vec::new();
    let baseline = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            budget,
            max_ply,
            &AtomicBool::new(false),
            &ZeroClock,
            Some(&mut |progress| accepted.push(progress.stage().unwrap())),
            None,
        )
        .unwrap();
    assert_eq!(baseline.main_line(), MateMainLine::Restored);
    let (_, last_tightening) = accepted
        .iter()
        .rfind(|(stage, _)| *stage == MateStage::UpperBound)
        .expect("the initial upper bound must tighten");
    assert_eq!(Some(*last_tightening), baseline.upper_bound());
    let original_bound = accepted[0].1;
    for (reject, last, shortest, main_line) in [
        (
            MateStage::Exists,
            None,
            MateShortest::NotRequested,
            MateMainLine::NotRequested,
        ),
        (
            MateStage::UpperBound,
            Some((MateStage::Exists, original_bound)),
            MateShortest::UpperBound(MateReason::Stopped),
            MateMainLine::NotRequested,
        ),
        (
            MateStage::MainLine,
            Some((MateStage::Shortest, 3)),
            MateShortest::Exact(3),
            MateMainLine::UpperBound(MateReason::Stopped),
        ),
    ] {
        let index = accepted
            .iter()
            .position(|(stage, _)| *stage == reject)
            .expect("the baseline must accept the tested stage");
        let stop = AtomicBool::new(false);
        let stages = RefCell::new(Vec::new());
        let rejected = Cell::new(None);
        let result = solver
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                MateGoal::Shortest,
                budget,
                max_ply,
                &stop,
                &ZeroClock,
                Some(&mut |progress| stages.borrow_mut().push(progress.stage().unwrap())),
                Some(&mut |plies| {
                    if stages.borrow().len() == index {
                        rejected.set(Some(plies));
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
            )
            .unwrap();
        let stages = stages.into_inner();
        assert_eq!(stages, accepted[..index], "{reject:?}");
        let proposed = if reject == MateStage::MainLine {
            3
        } else {
            accepted[index].1
        };
        assert_eq!(rejected.get(), Some(proposed), "{reject:?}");
        assert_eq!(stages.last().copied(), last, "{reject:?}");
        assert!(
            reject != MateStage::UpperBound || stages.len() == 1 && proposed < original_bound,
            "expected a tightening after Exists, got {proposed} after {stages:?}"
        );
        let bound = last.map(|(_, plies)| plies);
        assert_eq!(result.shortest(), shortest, "{reject:?}");
        assert_eq!(result.main_line(), main_line, "{reject:?}");
        assert_eq!(
            result.reason(),
            bound.is_none().then_some(MateReason::Stopped),
            "{reject:?}"
        );
        assert_eq!(result.upper_bound(), bound, "{reject:?}");
        assert_eq!(
            result.verified_status(),
            bound.map_or(MateStatus::Unknown, |_| MateStatus::Mate),
            "{reject:?}"
        );
        assert_eq!(
            result.verification_status(),
            bound.map_or(VerificationStatus::Incomplete, |_| {
                VerificationStatus::Passed
            }),
            "{reject:?}"
        );
        assert_eq!(
            result.upper_bound_moves().map(<[_]>::len),
            bound.map(|plies| plies as usize),
            "{reject:?}"
        );
        assert_eq!(
            result.moves(),
            result.upper_bound_moves().unwrap_or_default(),
            "{reject:?}"
        );
        if bound.is_some() {
            assert_checking_win(&game, Color::Black, result.moves());
        } else {
            assert!(result.moves().is_empty(), "{reject:?}");
        }
    }
}

#[test]
fn shortest_goal_polls_no_mate_before_accepting_it_but_any_does_not() {
    let game = internal_fixture("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    for (goal, status, reason) in [
        (MateGoal::Any, MateStatus::NoMate, None),
        (
            MateGoal::Shortest,
            MateStatus::Unknown,
            Some(MateReason::Stopped),
        ),
    ] {
        let stop = AtomicBool::new(false);
        let result = solver
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                goal,
                32,
                NonZeroU32::MIN,
                &stop,
                &ZeroClock,
                None,
                Some(&mut |height| {
                    assert_eq!(height, 0);
                    stop.store(true, Ordering::Relaxed);
                }),
            )
            .unwrap();
        assert_eq!(result.verified_status(), status);
        assert_eq!(result.reason(), reason);
        assert_eq!(result.shortest(), MateShortest::NotRequested);
        assert_eq!(result.upper_bound(), None);
        assert_eq!(result.upper_bound_moves(), None);
    }
}

const SAME_LENGTH_COOK: &str = "11k/10R1/12/8Q3/12/12/12/12/12/12/12/12 b - 1";
const FIVE_PLY_COOK: &str = "12/12/12/12/12/12/12/12/2Q9/2R9/12/k11 b - 1";
const OPTIONAL_FINAL_COOK: &str = "12/12/12/12/12/12/12/10Q1/12/12/10R1/11k b - 1";
const TIGHTENABLE_COOK: &str = "12/12/12/12/12/12/12/12/10Q1/10G1/12/11k b - 1";
const PROMOTION_COOK: &str = "11k/12/12/12/11R/12/12/12/12/12/12/K11 b - 1";

fn cook_goal(extra_plies: u8, count_final_move: bool) -> MateGoal {
    MateGoal::ShortestAndCooks(MateCookScope {
        extra_plies,
        count_final_move,
    })
}

fn cook_result(game: &Game, extra_plies: u8, count_final_move: bool) -> MateResult {
    MateSolver::with_entry_count(1)
        .unwrap()
        .solve(
            game.position(),
            game.rules().into(),
            cook_goal(extra_plies, count_final_move),
            8_192,
            NonZeroU32::new(12).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap()
}

// Compare the reported branch, not the shortest cook across all branches. Verify its
// length, divergence, legal checking moves, adjudication, and (if restored) optimal suffix.
fn assert_oracle_cook<'a>(
    game: &Game,
    result: &'a MateResult,
    n: u32,
    extra_plies: u8,
    count_final_move: bool,
    expected_ply: u32,
) -> &'a MateCookFound {
    assert_eq!(result.shortest(), MateShortest::Exact(n));
    assert_eq!(result.main_line(), MateMainLine::Restored);
    assert_eq!(result.stats().contradictions(), 0);
    let MateCook::Found(cook) = result.cook() else {
        panic!("expected a verified cook: {result:?}");
    };
    let p = expected_ply as usize;
    let attacker = game.position().side_to_move();
    assert_eq!(cook.ply(), expected_ply);
    assert_eq!(cook.limit(), n + u32::from(extra_plies));
    assert_eq!(cook.final_move_counted(), count_final_move || n == 1);
    assert_eq!(&cook.moves()[..p], &result.moves()[..p]);
    assert_ne!(cook.alternative(), result.moves()[p]);
    assert_eq!(cook.alternative(), cook.moves()[p]);
    assert_eq!(cook.plies(), cook.moves().len() as u32);
    assert!(cook.plies() <= cook.limit());
    let branches = reference::cooks(
        &oracle_line(game),
        result.moves(),
        u32::from(extra_plies),
        count_final_move,
    )
    .unwrap();
    let reference = branches
        .iter()
        .find(|branch| branch.ply == expected_ply && branch.mv == cook.alternative())
        .expect("the reported branch must mate within scope");
    if matches!(cook.line_status(), MateCookLine::UpperBound(_)) {
        assert!(reference.plies <= cook.plies());
    } else {
        assert_eq!(reference.plies, cook.plies());
    }

    let mut replay = oracle_line(game);
    for &mv in &cook.moves()[..=p] {
        replay.play_checking_move(attacker, mv).unwrap();
    }
    let suffix = &cook.moves()[p + 1..];
    if cook.line_status() == MateCookLine::Restored {
        assert_eq!(
            reference::line_remaining_plies(&replay, attacker, suffix, suffix.len() as u32)
                .unwrap(),
            (0..=suffix.len() as u32)
                .rev()
                .map(Some)
                .collect::<Vec<_>>()
        );
    }
    for &mv in suffix {
        replay.play_checking_move(attacker, mv).unwrap();
    }
    replay.assert_win(attacker);
    cook
}

fn assert_no_cook(game: &Game, extra_plies: u8, n: u32) {
    let result = cook_result(game, extra_plies, false);
    assert_eq!(result.shortest(), MateShortest::Exact(n));
    assert_eq!(result.main_line(), MateMainLine::Restored);
    assert_eq!(result.stats().contradictions(), 0);
    assert!(
        reference::cooks(
            &oracle_line(game),
            result.moves(),
            u32::from(extra_plies),
            false
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        result.cook(),
        &MateCook::None {
            limit: n + u32::from(extra_plies),
            final_move_counted: n == 1
        }
    );
}

#[test]
fn article_34_solver_matches_the_full_width_oracle_with_minimum_tables() {
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let max_ply = NonZeroU32::new(7).unwrap();
    for (sfen, rules, extension, expected_length, expected_cook) in [
        (CAPTURE_IN_ONE, E2, 0, Some(1), true),
        (DETOUR, E2, 0, Some(3), false),
        (SAME_LENGTH_COOK, E2, 0, Some(3), true),
        (
            "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
            E2,
            0,
            None,
            false,
        ),
        (DEFENDING_RETURN, E1_E2, 0, None, false),
        (RETURNING_DETOUR, E1_E2, 2, Some(1), false),
    ] {
        let game = mate_fixture(sfen, rules);
        let rules = game.rules().into();
        let attacker = game.position().side_to_move();
        let (expected, _) = reference::search(game.position(), rules, max_ply).unwrap();
        let result = solver
            .solve(
                game.position(),
                rules,
                cook_goal(extension, false),
                8_192,
                max_ply,
                &AtomicBool::new(false),
                &ZeroClock,
            )
            .unwrap();
        assert_eq!(result.stats().contradictions(), 0, "{sfen}");
        let expected_status = if let Some(n) = expected_length {
            assert!(
                matches!(expected, reference::Reference::Proved(_)),
                "{sfen}: {expected:?}"
            );
            assert_eq!(
                shortest_mate_plies(&game, attacker, max_ply.get()),
                Some(n),
                "{sfen}"
            );
            assert_eq!(result.shortest(), MateShortest::Exact(n), "{sfen}");
            assert_oracle_main_line(&game, &result, n);
            let cooks = reference::cooks(
                &oracle_line(&game),
                result.moves(),
                u32::from(extension),
                false,
            )
            .unwrap();
            assert_eq!(!cooks.is_empty(), expected_cook, "{sfen}");
            match result.cook() {
                MateCook::Found(cook) if expected_cook => {
                    assert!(
                        cooks.iter().any(|branch| {
                            (branch.ply, branch.mv, branch.plies)
                                == (cook.ply(), cook.alternative(), cook.plies())
                        }),
                        "{sfen}: {cook:?} not among {cooks:?}"
                    );
                    assert_checking_win(&game, attacker, cook.moves());
                }
                MateCook::None { .. } if !expected_cook => {}
                got => panic!("{sfen}: expected cook={expected_cook}, got {got:?}"),
            }
            MateStatus::Mate
        } else {
            assert_eq!(expected, reference::Reference::Disproved, "{sfen}");
            assert_eq!(result.shortest(), MateShortest::NotRequested, "{sfen}");
            assert_eq!(result.cook(), &MateCook::NotRequested, "{sfen}");
            MateStatus::NoMate
        };
        assert_eq!(
            result.verified_status(),
            expected_status,
            "{sfen}: {result:?}"
        );
    }
}

#[test]
fn article_34_returning_alternative_consumes_no_cook_query_visits() {
    let game = mate_fixture("11k/10G1/10P1/12/12/12/12/12/12/12/12/12 b - 1", E2);
    let mut referee = referee(&game);
    for text in ["2b1b", "1a2b", "1b1c", "2b1a"] {
        let mv = minase_core::notation::usi::parse(referee.position(), text).unwrap();
        assert_eq!(referee.play(mv).unwrap().0, Status::Ongoing, "{text}");
    }
    // The Gold on 1c has two checks. Going to 2b mates because the pawn
    // protects it; going to 1b instead returns to the first checked position.
    let main = minase_core::notation::usi::parse(referee.position(), "1c2b").unwrap();
    let alternative = minase_core::notation::usi::parse(referee.position(), "1c1b").unwrap();
    let generator = MoveGenerator::new(game.rules().moves);
    let checks: Vec<_> = referee
        .legal_moves()
        .into_iter()
        .filter(|&mv| mv != main && referee.position().gives_check(&generator, mv))
        .collect();
    assert_eq!(checks, [alternative]);
    let (finish, undo) = referee.play(main).unwrap();
    assert_eq!(
        finish,
        Status::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Mate,
        })
    );
    referee.unplay(undo);
    let (status, undo) = referee.play(alternative).unwrap();
    assert_eq!(status, Status::Recurrence { ply: 1 });
    referee.unplay(undo);

    let stop = AtomicBool::new(false);
    let mut work = internal_work(&stop);
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, game.rules().moves);
    for extra_plies in [0, 1, 2] {
        let visits_before = work.stats.visits();
        assert_eq!(
            check_cooks(
                &mut referee,
                internal_query(1),
                &[main],
                MateCookScope {
                    extra_plies,
                    count_final_move: false,
                },
                3,
                &mut ReuseTable::default(),
                &mut work,
                &mut adviser,
            ),
            MateCook::None {
                limit: 1 + u32::from(extra_plies),
                final_move_counted: true,
            }
        );
        assert_eq!(
            work.stats.visits(),
            visits_before,
            "extension {extra_plies}"
        );
    }
}

#[test]
fn article_34_a_cook_may_use_an_ongoing_future_main_line_position() {
    // Against 1a1b, the queen can check again from 3b after either first
    // check. If White answers 1b2c, the queen can finally take the king.
    let game = mate_fixture("11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1", E2);
    let main = ["3d3a", "1a1b", "3a3b", "1b2c", "3b2c"].map(|text| fixture_move(&game, text));
    let alternative =
        ["3d3c", "1a1b", "3c3b", "1b2c", "3b2c"].map(|text| fixture_move(&game, text));
    for line in [&main, &alternative] {
        assert_checking_win(&game, Color::Black, line);
    }

    let mut referee = referee(&game);
    let mut replay_prefix = |line: &[Move; 5]| {
        referee.with_undos(4, |referee, undos| {
            for &mv in &line[..3] {
                let (status, undo) = referee.play(mv).unwrap();
                assert_eq!(status, Status::Ongoing, "{mv:?}");
                undos.push(undo);
            }
            let merge = referee.position().clone();
            // Play a reply so the merged position is no longer the tip.
            let (status, undo) = referee.play(line[3]).unwrap();
            assert_eq!(status, Status::Ongoing);
            undos.push(undo);
            merge
        })
    };
    // A previous trial of the main prefix must not mark its positions as
    // seen on the alternative. The merge is ongoing, not a terminal capture.
    assert_eq!(replay_prefix(&main), replay_prefix(&alternative));

    assert_eq!(shortest_mate_plies(&game, Color::Black, 5), Some(5));
    let expected = reference::CookBranch {
        ply: 0,
        mv: alternative[0],
        plies: 5,
    };
    assert_eq!(
        reference::cooks(&oracle_line(&game), &main, 0, false).unwrap(),
        [expected]
    );

    let stop = AtomicBool::new(false);
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, game.rules().moves);
    let mut work = Work {
        limit: 2_000,
        ..internal_work(&stop)
    };
    let cook = check_cooks(
        &mut referee,
        internal_query(5),
        &main,
        MateCookScope::default(),
        5,
        &mut ReuseTable::default(),
        &mut work,
        &mut adviser,
    );
    let MateCook::Found(cook) = cook else {
        panic!("expected the merging cook, got {cook:?}");
    };
    assert_eq!(cook.ply(), expected.ply);
    assert_eq!(cook.alternative(), expected.mv);
    assert_eq!(cook.plies(), expected.plies);
    assert_eq!(cook.line_status(), MateCookLine::Restored);
    assert_checking_win(&game, Color::Black, cook.moves());
}

#[test]
fn article_34_a_cook_can_merge_into_an_unvisited_main_line_position() {
    // The kirin can check from 1j or 3l. Against either check the boxed-in
    // king has no move and the only reply is 12j12k. The kirin then jumps
    // over a pawn to capture the king at 1l, merging the two lines.
    let game = internal_fixture("12/12/12/12/12/12/12/12/12/p8O2/10pp/10pk b - 1");
    let result = cook_result(&game, 0, false);
    let cook = assert_oracle_cook(&game, &result, 3, 0, false, 0);
    let main_end = replay_checking_moves(&game, Color::Black, result.moves());
    let cook_end = replay_checking_moves(&game, Color::Black, cook.moves());
    assert_eq!(main_end.position(), cook_end.position());
}

#[test]
fn same_length_cook_diverges_on_an_attacking_turn_and_deeper_cooks_take_precedence() {
    let game = mate_fixture(SAME_LENGTH_COOK, E2);
    for (count_final_move, ply) in [(false, 0), (true, 2)] {
        let result = cook_result(&game, 0, count_final_move);
        let cook = assert_oracle_cook(&game, &result, 3, 0, count_final_move, ply);
        assert_eq!(cook.plies(), 3);
        assert_eq!(cook.line_status(), MateCookLine::Restored);
        assert!(
            reference::cooks(&oracle_line(&game), result.moves(), 0, count_final_move)
                .unwrap()
                .iter()
                .any(|branch| branch.ply == 0)
        );
    }
}

fn check_cook_extension(game: &Game, main: &[Move], extension: u8) -> MateCook {
    let n = u32::try_from(main.len()).unwrap();
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, game.rules().moves);
    let stop = AtomicBool::new(false);
    let mut work = Work {
        limit: 8_192,
        ..internal_work(&stop)
    };
    check_cooks(
        &mut referee(game),
        internal_query(n),
        main,
        MateCookScope {
            extra_plies: extension,
            count_final_move: false,
        },
        n + 2,
        &mut ReuseTable::default(),
        &mut work,
        &mut adviser,
    )
}

#[test]
fn article_34_cook_stage_accepts_a_nonrecurring_detour_only_at_extension_two() {
    let game = mate_fixture(DETOUR, E2);
    let main = ["2d1c", "1a2a", "3d3a"].map(|text| fixture_move(&game, text));
    for extension in [0, 1, 2] {
        let cooks =
            reference::cooks(&oracle_line(&game), &main, u32::from(extension), false).unwrap();
        let actual = check_cook_extension(&game, &main, extension);
        if extension < 2 {
            assert_eq!(cooks, []);
            assert_eq!(
                actual,
                MateCook::None {
                    limit: 3 + u32::from(extension),
                    final_move_counted: false,
                }
            );
        } else {
            let MateCook::Found(cook) = actual else {
                panic!("expected a five-ply cook, got {actual:?}");
            };
            assert_eq!((cook.ply(), cook.limit(), cook.plies()), (2, 5, 5));
            assert!(cooks.contains(&reference::CookBranch {
                ply: cook.ply(),
                mv: cook.alternative(),
                plies: cook.plies(),
            }));
            assert_checking_win(&game, Color::Black, cook.moves());
        }
    }
}

#[test]
fn article_34_cook_stage_rejects_the_return_even_with_two_extra_plies() {
    // Only the lion's jitto maintains the check without allowing the king or
    // another white piece to capture it. The soaring eagle can answer by jitto.
    let game = internal_fixture(RETURNING_DETOUR);
    let main = [fixture_move(&game, "1c1a")];
    let (jitto, after_jitto) = fixture_step(&game, "1c1b1c");
    let returns = fixture_move(&after_jitto, "6a5b6a");
    let replies = after_jitto.legal_moves();
    assert!(replies.contains(&returns));
    // If we play on instead of closing the return, every reply leaves the
    // white king available for capture. Only Article 34 spoils this detour.
    for mv in replies {
        let mut after = after_jitto.clone();
        assert_eq!(after.play(mv), Ok(GameStatus::Ongoing));
        assert!(after.can_capture_last_royal(), "{mv:?}");
        if mv == returns {
            assert_eq!(after.position(), game.position());
        }
    }
    let mut line = replay_checking_moves(&game, Color::Black, &[jitto]);
    assert_eq!(
        line.play_checking_move(Color::Black, returns),
        Err(reference::LineError::Recurrence(returns))
    );

    for extension in [0, 1, 2] {
        assert_eq!(
            reference::cooks(&oracle_line(&game), &main, u32::from(extension), false).unwrap(),
            []
        );
        assert_eq!(
            check_cook_extension(&game, &main, extension),
            MateCook::None {
                limit: 1 + u32::from(extension),
                final_move_counted: true,
            }
        );
    }
}

#[test]
fn extension_finds_a_nonterminal_alternative_at_the_last_attacking_turn() {
    let game = mate_fixture(DETOUR, E2);
    for extra_plies in [0, 1] {
        assert_no_cook(&game, extra_plies, 3);
    }
    for count_final_move in [false, true] {
        let result = cook_result(&game, 2, count_final_move);
        let cook = assert_oracle_cook(&game, &result, 3, 2, count_final_move, 2);
        assert_eq!(cook.plies(), 5, "{result:?}");
        assert_eq!(cook.line_status(), MateCookLine::Restored);
        assert!(
            reference::cooks(&oracle_line(&game), result.moves(), 2, count_final_move)
                .unwrap()
                .iter()
                .any(|branch| branch.ply == 0 && branch.plies == 5)
        );
    }
}

#[test]
fn alternative_immediate_finish_is_optional_but_always_counts_in_one_ply() {
    let game = mate_fixture(OPTIONAL_FINAL_COOK, E2);
    for extra_plies in [0, 1] {
        assert_no_cook(&game, extra_plies, 3);
        let result = cook_result(&game, extra_plies, true);
        let cook = assert_oracle_cook(&game, &result, 3, extra_plies, true, 2);
        assert_eq!(cook.plies(), 3);
        assert_eq!(cook.line_status(), MateCookLine::Restored);
    }

    let game = mate_fixture("11k/9G2/10R1/8R3/12/12/12/12/12/12/12/12 b - 1", E2);
    for count_final_move in [false, true] {
        let result = cook_result(&game, 0, count_final_move);
        let cook = assert_oracle_cook(&game, &result, 1, 0, count_final_move, 0);
        assert_eq!(cook.line_status(), MateCookLine::Restored);
    }
}

#[test]
fn articles_18_5_and_21_1_promotion_distinguishes_two_captures_on_the_same_squares() {
    let game = internal_fixture(PROMOTION_COOK);
    let result = cook_result(&game, 0, false);
    let cook = assert_oracle_cook(&game, &result, 1, 0, false, 0);
    let main = result.moves()[0];
    let alternative = cook.alternative();
    assert_eq!(
        (main.from, main.to, main.mid),
        (alternative.from, alternative.to, alternative.mid)
    );
    assert_ne!(main.promote, alternative.promote);
}

#[test]
fn cooks_unstarted_reports_the_stage_that_stopped_and_never_claims_an_unaccepted_mate() {
    let game = mate_fixture(CAPTURE_IN_ONE, E2);
    for (abort_at_poll, expected_stages, shortest, main_line, cook) in [
        (
            1,
            &[][..],
            MateShortest::NotRequested,
            MateMainLine::NotRequested,
            MateCook::NotRequested,
        ),
        (
            2,
            &[MateStage::Exists][..],
            MateShortest::UpperBound(MateReason::Stopped),
            MateMainLine::NotRequested,
            MateCook::Unstarted(MateReason::Stopped),
        ),
        (
            3,
            &[MateStage::Exists, MateStage::Shortest][..],
            MateShortest::Exact(1),
            MateMainLine::UpperBound(MateReason::Stopped),
            MateCook::Unstarted(MateReason::Stopped),
        ),
    ] {
        let stop = AtomicBool::new(false);
        let mut polls = 0;
        let mut stages = Vec::new();
        let result = MateSolver::with_entry_count(1)
            .unwrap()
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                cook_goal(0, false),
                100,
                NonZeroU32::MIN,
                &stop,
                &ZeroClock,
                Some(&mut |progress| stages.push(progress.stage().unwrap().0)),
                Some(&mut |_| {
                    polls += 1;
                    if polls == abort_at_poll {
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
            )
            .unwrap();
        assert_eq!(stages, expected_stages);
        assert_eq!(result.cook(), &cook);
        assert_eq!(result.shortest(), shortest);
        assert_eq!(result.main_line(), main_line);
        let (status, verification, reason, bound, winner) = if expected_stages.is_empty() {
            (
                MateStatus::Unknown,
                VerificationStatus::Incomplete,
                Some(MateReason::Stopped),
                None,
                None,
            )
        } else {
            (
                MateStatus::Mate,
                VerificationStatus::Passed,
                None,
                Some(1),
                Some(Color::Black),
            )
        };
        assert_eq!(result.verified_status(), status);
        assert_eq!(result.verification_status(), verification);
        assert_eq!(result.reason(), reason);
        assert_eq!(result.upper_bound(), bound);
        assert_eq!(
            result.upper_bound_moves().map(<[Move]>::len),
            bound.map(|n| n as usize)
        );
        assert_eq!(
            result.moves(),
            result.upper_bound_moves().unwrap_or_default()
        );
        if let Some(winner) = winner {
            assert_checking_win(&game, winner, result.moves());
        } else {
            assert!(result.moves().is_empty());
        }
    }
}

#[test]
fn cook_accepted_before_stop_keeps_the_line_and_only_claims_a_length_proved_before_stop() {
    for (sfen, extra_plies, ply, expected) in [
        (
            SAME_LENGTH_COOK,
            0,
            0,
            MateCookLine::ExactLengthUpperBoundLine(MateReason::Stopped),
        ),
        (DETOUR, 2, 2, MateCookLine::UpperBound(MateReason::Stopped)),
    ] {
        let game = mate_fixture(sfen, E2);
        let stop = AtomicBool::new(false);
        let mut accepted = None;
        let result = MateSolver::with_entry_count(1)
            .unwrap()
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                cook_goal(extra_plies, false),
                8_192,
                NonZeroU32::new(12).unwrap(),
                &stop,
                &ZeroClock,
                Some(&mut |progress| {
                    if let Some((MateStage::Cooks, n)) = progress.stage() {
                        assert_eq!(accepted, None);
                        accepted = Some(n);
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
                None,
            )
            .unwrap();
        assert_eq!(accepted, Some(3));
        let cook = assert_oracle_cook(&game, &result, 3, extra_plies, false, ply);
        assert_eq!(cook.line_status(), expected);
    }
}

#[test]
fn a_stop_at_the_cooks_acceptance_poll_rejects_both_kinds_of_cook() {
    use std::cell::Cell;

    for (game, n, ply) in [
        (mate_fixture(SAME_LENGTH_COOK, E2), 3, 0),
        (internal_fixture(PROMOTION_COOK), 1, 0),
    ] {
        let baseline = cook_result(&game, 0, false);
        assert_oracle_cook(&game, &baseline, n, 0, false, ply);

        let stop = AtomicBool::new(false);
        let main_line_accepted = Cell::new(false);
        let mut cooks_notified = false;
        let result = MateSolver::with_entry_count(1)
            .unwrap()
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                cook_goal(0, false),
                1_000,
                NonZeroU32::new(12).unwrap(),
                &stop,
                &ZeroClock,
                Some(&mut |progress| match progress.stage() {
                    Some((MateStage::MainLine, _)) => main_line_accepted.set(true),
                    Some((MateStage::Cooks, _)) => cooks_notified = true,
                    _ => {}
                }),
                Some(&mut |plies| {
                    if main_line_accepted.get() {
                        assert_eq!(plies, n);
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
            )
            .unwrap();
        assert!(stop.load(Ordering::Relaxed));
        assert!(!cooks_notified);
        assert_eq!(result.main_line(), MateMainLine::Restored);
        assert_eq!(result.moves(), baseline.moves());
        assert_eq!(
            result.cook(),
            &MateCook::Unknown {
                limit: n,
                final_move_counted: n == 1,
                reason: MateReason::Stopped
            }
        );
    }
}

#[test]
fn cook_limit_equal_to_max_ply_is_searched_but_higher_limit_is_refused() {
    let game = internal_fixture(PROMOTION_COOK);
    for max_ply in [1, 2] {
        let mut stages = Vec::new();
        let result = MateSolver::with_entry_count(1)
            .unwrap()
            .solve_with_callbacks(
                game.position(),
                game.rules().into(),
                cook_goal(1, false),
                100,
                NonZeroU32::new(max_ply).unwrap(),
                &AtomicBool::new(false),
                &ZeroClock,
                Some(&mut |progress| stages.push((progress.stage().unwrap(), progress.visits()))),
                None,
            )
            .unwrap();
        if max_ply == 1 {
            assert_eq!(
                result.cook(),
                &MateCook::Unknown {
                    limit: 2,
                    final_move_counted: true,
                    reason: MateReason::MaxPly
                }
            );
            assert_eq!(
                stages.last(),
                Some(&((MateStage::MainLine, 1), result.stats().visits()))
            );
        } else {
            assert_oracle_cook(&game, &result, 1, 1, false, 0);
            assert_eq!(
                stages.last().map(|&(stage, _)| stage),
                Some((MateStage::Cooks, 1))
            );
        }
    }
}

#[test]
fn an_alternative_cut_off_by_the_visit_budget_does_not_prove_absence() {
    let game = mate_fixture(SAME_LENGTH_COOK, E2);
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let mut main_line_visits = None;
    let max_ply = NonZeroU32::new(12).unwrap();
    let stop = AtomicBool::new(false);
    solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            MateGoal::Shortest,
            8_192,
            max_ply,
            &stop,
            &ZeroClock,
            Some(&mut |progress| {
                if let Some((MateStage::MainLine, 3)) = progress.stage() {
                    main_line_visits = Some(progress.visits());
                }
            }),
            None,
        )
        .unwrap();
    let result = solver
        .solve(
            game.position(),
            game.rules().into(),
            cook_goal(0, false),
            main_line_visits.unwrap(),
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.main_line(), MateMainLine::Restored);
    assert_eq!(
        result.cook(),
        &MateCook::Unknown {
            limit: 3,
            final_move_counted: false,
            reason: MateReason::NodeBudget
        }
    );
}

#[test]
fn article_22_1_a_checking_alternative_that_awards_defender_victory_is_not_a_cook() {
    use minase_core::{WinReason, notation::usi};

    let game = mate_fixture(
        "P10k/10K1/12/12/12/12/12/12/12/12/12/r11 b - 1",
        "L0,P0,R1,E0,E1",
    );
    let alternative = usi::parse(game.position(), "2b1b").unwrap();
    let mut after = game.clone();
    assert_eq!(
        after.play(alternative),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::White,
            reason: WinReason::PieceExhaustion,
        }))
    );
    assert!(
        after
            .position()
            .is_in_check(&MoveGenerator::new(game.rules().moves))
    );
    assert_no_cook(&game, 0, 1);
}

#[test]
fn an_accepted_cook_is_tightened_from_its_first_witness_to_the_oracle_length() {
    let game = mate_fixture(TIGHTENABLE_COOK, E2);
    let stop = AtomicBool::new(false);
    let max_ply = NonZeroU32::new(9).unwrap();
    let mut solver = MateSolver::with_entry_count(1).unwrap();
    let interrupted = solver
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            cook_goal(2, false),
            8_192,
            max_ply,
            &stop,
            &ZeroClock,
            Some(&mut |progress| {
                if matches!(progress.stage(), Some((MateStage::Cooks, 3))) {
                    stop.store(true, Ordering::Relaxed);
                }
            }),
            None,
        )
        .unwrap();
    let upper = assert_oracle_cook(&game, &interrupted, 3, 2, false, 0);
    assert_eq!(
        upper.line_status(),
        MateCookLine::UpperBound(MateReason::Stopped)
    );
    assert_eq!(upper.plies(), 5);

    stop.store(false, Ordering::Relaxed);
    let complete = solver
        .solve(
            game.position(),
            game.rules().into(),
            cook_goal(2, false),
            8_192,
            max_ply,
            &stop,
            &ZeroClock,
        )
        .unwrap();
    let exact = assert_oracle_cook(&game, &complete, 3, 2, false, 0);
    assert_eq!(exact.alternative(), upper.alternative());
    assert_eq!(exact.plies(), 3);
    assert_eq!(exact.line_status(), MateCookLine::Restored);
}

#[test]
fn cooks_accepts_verified_absence_at_the_visit_limit_with_or_without_alternatives() {
    for (game, n) in [
        // White plays the last ply. Black's alternative at the root remains ongoing
        // after that move and must be disproved by a bounded query (Article 22.1).
        (
            mate_fixture(
                "12/12/12/12/12/12/12/12/12/9B1K/10pL/10pk b - 1",
                "L0,P0,R1,E0,E1",
            ),
            2,
        ),
        // The pawn and bishop occupy the other adjacent checking destinations;
        // the lance and bishop block each other's only way out.
        (
            internal_fixture("10Pk/10KB/10L1/12/12/12/12/12/12/12/12/12 b - 1"),
            1,
        ),
    ] {
        let mut solver = MateSolver::with_entry_count(1).unwrap();
        let mut solve = |budget| {
            let mut stages = Vec::new();
            let result = solver
                .solve_with_callbacks(
                    game.position(),
                    game.rules().into(),
                    cook_goal(0, false),
                    budget,
                    NonZeroU32::new(8).unwrap(),
                    &AtomicBool::new(false),
                    &ZeroClock,
                    Some(&mut |progress| {
                        if let Some((stage, _)) = progress.stage() {
                            stages.push((stage, progress.visits()));
                        }
                    }),
                    None,
                )
                .unwrap();
            (result, stages)
        };
        let (baseline, stages) = solve(100);
        assert_eq!(baseline.shortest(), MateShortest::Exact(n));
        assert_oracle_main_line(&game, &baseline, n);
        assert!(
            reference::cooks(&oracle_line(&game), baseline.moves(), 0, false)
                .unwrap()
                .is_empty()
        );
        let expected = MateCook::None {
            limit: n,
            final_move_counted: n == 1,
        };
        assert_eq!(baseline.cook(), &expected);
        let [
            ..,
            (MateStage::MainLine, main_visits),
            (MateStage::Cooks, cook_visits),
        ] = stages.as_slice()
        else {
            panic!("{stages:?}");
        };
        if n == 1 {
            let generator = MoveGenerator::new(game.rules().moves);
            assert!(
                game.legal_moves()
                    .into_iter()
                    .filter(|&mv| mv != baseline.moves()[0])
                    .all(|mv| !captures_last_royal(game.position(), mv)
                        && !game.position().gives_check(&generator, mv))
            );
            assert_eq!(cook_visits, main_visits);
        } else {
            assert!(cook_visits > main_visits);
        }
        let (at_limit, limited_stages) = solve(*cook_visits);
        assert_eq!(at_limit.stats().visits(), *cook_visits);
        assert_eq!(at_limit.cook(), &expected);
        assert_eq!(
            limited_stages.last(),
            Some(&(MateStage::Cooks, *cook_visits))
        );
        assert_eq!(at_limit.main_line(), MateMainLine::Restored);
    }
}

#[test]
fn a_cook_contradicting_the_main_lines_exact_length_is_counted_and_not_accepted() {
    let game = internal_fixture(PROMOTION_COOK);
    let mv = minase_core::notation::usi::parse(game.position(), "1e1a").unwrap();
    let stop = AtomicBool::new(false);
    let mut work = internal_work(&stop);
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, game.rules().moves);
    // Present a claim that the earliest win takes two plies, but there is a
    // different checking move that the referee adjudicates as an immediate win.
    let cook = check_cooks(
        &mut referee(&game),
        internal_query(2),
        &[mv],
        MateCookScope::default(),
        2,
        &mut ReuseTable::default(),
        &mut work,
        &mut adviser,
    );
    assert_eq!(
        cook,
        MateCook::Unknown {
            limit: 2,
            final_move_counted: false,
            reason: MateReason::Contradiction
        }
    );
    assert_eq!(work.stats.contradictions(), 1);
}

#[test]
fn a_same_length_cook_can_diverge_at_an_intermediate_attacking_turn() {
    let game = mate_fixture(FIVE_PLY_COOK, E2);
    let result = cook_result(&game, 0, false);
    let cook = assert_oracle_cook(&game, &result, 5, 0, false, 2);
    assert_eq!(cook.plies(), 5);
    assert_eq!(cook.line_status(), MateCookLine::Restored);
}

#[test]
fn article_22_1_an_omitted_exhaustion_win_precludes_proving_no_cook() {
    // The alternative lion check forces the bare king to take either the lion
    // or the bishop. Either capture loses by exhaustion.
    let game = mate_fixture(
        "K11/12/12/12/12/12/12/12/12/9N2/11B/10pk b - 1",
        "L0,P0,R1,E0,E1",
    );
    let (result, stages) = cook_result_with_stages(&game);
    assert_oracle_main_line(&game, &result, 1);
    assert_omitted_exhaustion_cook(&game, &[]);
    assert_eq!(
        result.cook(),
        &MateCook::Unknown {
            limit: 2,
            final_move_counted: true,
            reason: MateReason::ApproxImmediateWin,
        }
    );
    assert_eq!(stages.last(), Some(&(MateStage::MainLine, 1)));
}

#[test]
fn article_22_1_an_omitted_exhaustion_win_does_not_hide_a_cook_nearer_the_root() {
    // The same exhaustion branch appears on the last attacking turn, but
    // either lion approach from the original root can force a three-ply win.
    let game = mate_fixture(
        "12/12/12/12/12/12/12/8N3/9K2/12/10kB/9pp1 b - 1",
        "L0,P0,R1,E0,E1",
    );
    let (result, stages) = cook_result_with_stages(&game);
    assert_oracle_main_line(&game, &result, 3);
    assert_omitted_exhaustion_cook(&game, &result.moves()[..2]);
    let cook = assert_oracle_cook(&game, &result, 3, 1, false, 0);
    assert_eq!(cook.plies(), 3);
    assert_eq!(cook.line_status(), MateCookLine::Restored);
    assert_eq!(stages.last(), Some(&(MateStage::Cooks, 3)));
}

fn cook_result_with_stages(game: &Game) -> (MateResult, Vec<(MateStage, u32)>) {
    let mut stages = Vec::new();
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve_with_callbacks(
            game.position(),
            game.rules().into(),
            cook_goal(1, false),
            1_000,
            NonZeroU32::new(8).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
            Some(&mut |progress| stages.push(progress.stage().unwrap())),
            None,
        )
        .unwrap();
    (result, stages)
}

fn assert_omitted_exhaustion_cook(game: &Game, prefix: &[Move]) {
    use minase_core::{WinReason, notation::usi};

    let mut after = game.clone();
    for &mv in prefix {
        assert_eq!(after.play(mv), Ok(GameStatus::Ongoing));
    }
    let alternative = usi::parse(after.position(), "3j2k").unwrap();
    assert_eq!(after.play(alternative), Ok(GameStatus::Ongoing));
    assert!(
        after
            .position()
            .is_in_check(&MoveGenerator::new(game.rules().moves))
    );
    let replies = after.legal_moves();
    assert!(!replies.is_empty());
    for reply in replies {
        assert_eq!(
            after.clone().play(reply),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::PieceExhaustion,
            }))
        );
    }
    let stop = AtomicBool::new(false);
    let mut table = Table::new(1).unwrap();
    let mut adviser = Dfpn::new(&mut table, Color::Black, game.rules().moves);
    let mut referee = referee_after(game, prefix);
    assert_eq!(referee.play(alternative).unwrap().0, Status::Ongoing);
    assert_eq!(
        query_bounded(
            &mut referee,
            internal_query(1),
            &mut ReuseTable::default(),
            &mut internal_work(&stop),
            &mut adviser
        ),
        InternalAnswer::Unknown(MateReason::ApproxImmediateWin)
    );
}

// Output fixtures deliberately do not allocate either search table or load an evaluation network.
impl MateCookFound {
    pub(crate) fn for_usi_test(
        limit: u32,
        final_move_counted: bool,
        ply: u32,
        line_status: MateCookLine,
        moves: Vec<Move>,
    ) -> Self {
        assert!((ply as usize) < moves.len() && moves.len() <= limit as usize);
        Self {
            limit,
            final_move_counted,
            ply,
            line_status,
            moves,
        }
    }
}

impl MateResult {
    pub(crate) fn for_usi_mate_test(
        moves: Vec<Move>,
        shortest: MateShortest,
        main_line: MateMainLine,
        cook: MateCook,
    ) -> Self {
        let (moves, upper_bound_moves) = if main_line == MateMainLine::Restored {
            (moves.clone(), moves)
        } else {
            (Vec::new(), moves)
        };
        Self {
            core_status: MateCoreStatus::Mate(upper_bound_moves[0]),
            verification_status: VerificationStatus::Passed,
            moves,
            upper_bound_moves: Some(upper_bound_moves),
            shortest,
            main_line,
            cook,
            reason: None,
            failure_key: None,
            stats: MateStats::EMPTY,
        }
    }

    pub(crate) fn for_usi_unverified_test(
        core_status: MateCoreStatus,
        verification_status: VerificationStatus,
        reason: MateReason,
    ) -> Self {
        Self {
            core_status,
            verification_status,
            moves: Vec::new(),
            upper_bound_moves: None,
            shortest: MateShortest::NotRequested,
            main_line: MateMainLine::NotRequested,
            cook: MateCook::NotRequested,
            reason: Some(reason),
            failure_key: None,
            stats: MateStats::EMPTY,
        }
    }
}

mod rules;
