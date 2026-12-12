use std::sync::atomic::{AtomicU32, Ordering};

use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{Color, PieceCode, PieceKind, Rules};

use super::*;
use crate::search::alphabeta::royal::{
    captured_last_royal, captures_all_royals, captures_last_royal,
};

struct NoAdvice;

impl Advice for NoAdvice {
    fn lookup(&mut self, _: &minase_core::Position, _: Move, _: u32) -> Option<(Claim, u32)> {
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
    mate_fixture(sfen, "L0,P0,R1,E1,E2")
}

fn internal_query(game: &Game, limit: u32) -> InternalQuery<'_> {
    InternalQuery {
        game,
        limit,
        attacker: Color::Black,
        root_history_len: game.repetition_key_history().len(),
        prefer_escaping_reply: false,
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

#[test]
fn article_21_internal_query_resolves_finished_and_zero_limit_without_visits() {
    let ongoing = internal_fixture("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1");
    let mut attack_win = ongoing.clone();
    attack_win.resign(Color::White).unwrap();
    let mut defense_win = ongoing.clone();
    defense_win.resign(Color::Black).unwrap();
    let mut draw = ongoing.clone();
    draw.agree_draw().unwrap();
    let stop = AtomicBool::new(false);
    for (game, limit, expected) in [
        (
            &attack_win,
            0,
            InternalAnswer::Mate {
                first_move: None,
                upper_bound: 0,
                upper_bound_line: vec![],
            },
        ),
        (&defense_win, 1, InternalAnswer::NoMate { reply: None }),
        (&draw, 1, InternalAnswer::NoMate { reply: None }),
        (&ongoing, 0, InternalAnswer::NoMate { reply: None }),
    ] {
        let mut work = internal_work(&stop);
        let answer = query_internal(
            internal_query(game, limit),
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
            internal_query(&capture, 1),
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
    checked
        .play(usi::parse(checked.position(), "2c1c").unwrap())
        .unwrap();
    let reply = usi::parse(checked.position(), "1a2b").unwrap();
    assert_eq!(
        query_internal(
            internal_query(&checked, 1),
            &mut table,
            &mut work,
            &mut NoAdvice,
            |_, _, _| Ok((Claim::Disproof, Some(reply), true))
        ),
        InternalAnswer::NoMate { reply: Some(reply) }
    );

    let answer = query_internal(
        internal_query(&checked, 2),
        &mut table,
        &mut work,
        &mut NoAdvice,
        |_, _, _| Ok((Claim::Proof, None, false)),
    );
    assert!(
        matches!(&answer, InternalAnswer::Mate { first_move: None, upper_bound: 2, upper_bound_line }
        if upper_bound_line.len() == 2),
        "{answer:?}"
    );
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
            internal_fixture("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1"),
            128,
            MateStatus::NoMate,
            None,
        ),
        (internal_fixture(sfen), 0, MateStatus::Unknown, None),
    ] {
        let result = solver
            .solve(
                &game,
                MateGoal::Any,
                budget,
                NonZeroU32::new(3).unwrap(),
                &stop,
                &ZeroClock,
            )
            .unwrap();
        assert_eq!(result.verified_status(), status);
        assert_eq!(result.upper_bound(), height);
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
            internal_query(&game, 1),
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
fn ply_limit_is_checked_before_game_status() {
    let mut game = Game::new(Rules::JCSA);
    game.agree_draw().unwrap();
    assert_eq!(
        validate_root(&game, NonZeroU32::new(257).unwrap()),
        Err(MateSolveError::MaxPlyExceeded { max_ply: 257 })
    );
    assert_eq!(
        validate_root(&game, NonZeroU32::new(256).unwrap()),
        Err(MateSolveError::GameOver)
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
    for piece_count in [2, 3] {
        assert_eq!(
            validate_root(&root(Color::Black, piece_count), NonZeroU32::MIN),
            Ok(())
        );
    }
    assert_eq!(
        validate_root(&root(Color::White, 3), NonZeroU32::MIN),
        Ok(())
    );
    assert_eq!(
        validate_root(&root(Color::Black, 1), NonZeroU32::MIN),
        Err(MateSolveError::InvalidDefenderRoyals { count: 0 }),
    );
    let error = validate_root(&root(Color::Black, 4), NonZeroU32::MIN).unwrap_err();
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
    let result = MateSolver::new(1)
        .unwrap()
        .solve(
            &game,
            MateGoal::Any,
            10_000,
            NonZeroU32::new(MAX_PLY).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::Mate);
    assert!(result.moves().len() >= 3);
}

#[test]
fn article_23_root_rejects_a_blocked_attacker() {
    // 先手王の周囲3升は自駒で埋まり、歩と香の前にも自駒があるか盤端である。
    let game = Game::from_position(
        Rules::JCSA,
        position(
            Color::Black,
            &[
                (sq(0, 11), Color::Black, PieceKind::King),
                (sq(1, 11), Color::Black, PieceKind::Pawn),
                (sq(0, 10), Color::Black, PieceKind::Lance),
                (sq(1, 10), Color::Black, PieceKind::Lance),
                (sq(10, 1), Color::White, PieceKind::King),
            ],
        ),
    );
    assert_eq!(
        validate_root(&game, NonZeroU32::MIN),
        Err(MateSolveError::NoLegalMoves)
    );
}

#[test]
fn pre_stopped_search_keeps_zero_visits_and_measures_the_solve_interval() {
    struct Clock(AtomicU32);
    impl SearchClock for Clock {
        fn elapsed(&self) -> Duration {
            Duration::from_millis(if self.0.swap(1, Ordering::Relaxed) == 0 {
                40
            } else {
                47
            })
        }
    }

    let mut solver = MateSolver::new(1).unwrap();
    let result = solver
        .solve(
            &Game::new(Rules::JCSA),
            MateGoal::Any,
            100,
            NonZeroU32::MIN,
            &AtomicBool::new(true),
            &Clock(AtomicU32::new(0)),
        )
        .unwrap();
    assert_eq!(result.reason(), Some(MateReason::Stopped));
    assert_eq!(result.stats().visits(), 0);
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

fn shortest_result(game: &Game, entries: usize) -> MateResult {
    MateSolver::with_entry_count(entries)
        .unwrap()
        .solve(
            game,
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
    let attacker = game.position().side_to_move();
    let mut replay = game.clone();
    for &mv in line {
        assert_eq!(replay.result(), None);
        replay.play(mv).unwrap();
    }
    assert!(matches!(replay.result(), Some(GameResult::Win { winner, .. }) if winner == attacker));
}

fn assert_oracle_main_line(game: &Game, result: &MateResult, expected: u32) -> Game {
    assert_eq!(result.main_line(), MateMainLine::Restored, "{result:?}");
    assert_eq!(
        reference::line_remaining_plies(
            game,
            game.position().side_to_move(),
            result.moves(),
            expected,
        ),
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
        reference::shortest_mate_plies(game, game.position().side_to_move(), expected),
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
    assert_eq!(
        reference::shortest_mate_plies(&game, Color::Black, 2),
        Some(2)
    );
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
fn article_31_r1_shortest_mate_can_be_found_despite_a_checking_detour() {
    use minase_core::notation::usi;

    let game = mate_fixture(DETOUR, E2);
    let mut returned = game.clone();
    for text in ["2d1d", "1a2a", "1d2d", "2a1a", "2d1d"] {
        let mv = usi::parse(returned.position(), text).unwrap();
        assert_eq!(returned.play(mv).unwrap(), minase_core::GameStatus::Ongoing);
    }
    assert_eq!(
        returned.repetition_key_history()[1],
        returned.repetition_key_history()[5],
    );
    assert_oracle_shortest(&game, 3);
}

#[test]
fn article_31_r2_history_can_forbid_the_shortest_check() {
    use minase_core::notation::usi;

    let mut game = mate_fixture(
        "11k/12/11Q/9R2/12/12/12/12/12/12/12/12 w - 1",
        "L0,P0,R2,E2",
    );
    for text in ["1a2a", "1c2d", "2a1a"] {
        let mv = usi::parse(game.position(), text).unwrap();
        game.play(mv).unwrap();
    }
    let fresh = Game::from_position(game.rules(), game.position().clone());
    let forbidden = usi::parse(fresh.position(), "2d1c").unwrap();
    assert!(fresh.legal_moves().contains(&forbidden));
    assert!(!game.legal_moves().contains(&forbidden));
    assert_oracle_shortest(&fresh, 3);
    assert_oracle_shortest(&game, 5);
}

#[test]
fn article_21_3_main_line_prefers_an_escape_when_two_plies_remain() {
    use minase_core::{GameStatus, WinReason, notation::usi};

    let three = mate_fixture(DETOUR, E2);
    let mut five = mate_fixture(
        "11k/12/11Q/9R2/12/12/12/12/12/12/12/12 w - 1",
        "L0,P0,R2,E2",
    );
    for text in ["1a2a", "1c2d", "2a1a"] {
        five.play(usi::parse(five.position(), text).unwrap())
            .unwrap();
    }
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
    let game = mate_fixture("12/12/12/12/12/12/12/12/2Q9/2R9/12/k11 b - 1", E2);
    let result = shortest_result(&game, 1);
    assert_oracle_main_line(&game, &result, 5);

    let mut checked = game;
    checked.play(result.moves()[0]).unwrap();
    let mut short = checked.clone();
    short.play(checked.legal_moves()[0]).unwrap();
    assert_eq!(
        reference::shortest_mate_plies(&short, Color::Black, 3),
        Some(1)
    );

    checked.play(result.moves()[1]).unwrap();
    assert_eq!(
        reference::shortest_mate_plies(&checked, Color::Black, 3),
        Some(3)
    );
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
    let replies = checked.legal_moves();
    assert!(
        replies.iter().position(|&m| m == b).unwrap()
            < replies.iter().position(|&m| m == a).unwrap()
    );

    let mut after_b = checked.clone();
    assert_eq!(after_b.play(b).unwrap(), GameStatus::Ongoing);
    assert!(!after_b.can_capture_last_royal());
    assert_eq!(
        reference::shortest_mate_plies(&after_b, Color::Black, 5),
        Some(1)
    );

    let mut after_a = checked;
    assert_eq!(after_a.play(a).unwrap(), GameStatus::Ongoing);
    assert!(!after_a.can_capture_last_royal());
    assert_eq!(
        reference::shortest_mate_plies(&after_a, Color::Black, 5),
        Some(3)
    );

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
            &game,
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
    assert_eq!(proof[..3], [m0, b, mv(&after_b, "11i12j")]);
    for &mv in &proof[2..] {
        after_b.play(mv).unwrap();
    }
    assert_eq!(
        after_b.result(),
        Some(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture
        })
    );

    assert_eq!(result.shortest(), MateShortest::Exact(5));
    assert_eq!(result.moves()[..2], [m0, a]);
    assert_oracle_main_line(&game, &result, 5);
}

fn first_shortest_poll(solver: &mut MateSolver, game: &Game, max_ply: NonZeroU32) -> (u32, u64) {
    let stop = AtomicBool::new(false);
    let mut upper_bound = None;
    let result = solver
        .solve_with_callbacks(
            game,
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
fn one_ply_upper_bound_is_polled_again_without_spending_another_visit() {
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
                &game,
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
        };
        assert_eq!(
            stages,
            expected_stages
                .iter()
                .map(|&stage| (Some((stage, 1)), budget))
                .collect::<Vec<_>>()
        );
        if goal == MateGoal::Shortest {
            assert_eq!(result.stats().visits(), budget);
            assert_upper_bound(&game, &result, 1);
        } else {
            assert_eq!(result.verified_status(), MateStatus::Mate);
            assert_eq!(result.upper_bound_moves(), None);
        }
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
            &game,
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
            &game,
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
            &game,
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
            &game,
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
            &game,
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
    let game = mate_fixture(DETOUR, E2);
    let mut solver = MateSolver::with_entry_count(16).unwrap();
    let max_ply = NonZeroU32::new(9).unwrap();
    for reject in [
        MateStage::Exists,
        MateStage::UpperBound,
        MateStage::MainLine,
    ] {
        use std::cell::RefCell;

        let stop = AtomicBool::new(false);
        let stages = RefCell::new(Vec::new());
        let result = solver
            .solve_with_callbacks(
                &game,
                MateGoal::Shortest,
                8_192,
                max_ply,
                &stop,
                &ZeroClock,
                Some(&mut |progress| stages.borrow_mut().push(progress.stage().unwrap())),
                Some(&mut |_| {
                    let stages = stages.borrow();
                    let reject_now = match reject {
                        MateStage::Exists => stages.is_empty(),
                        MateStage::UpperBound => {
                            matches!(stages.as_slice(), [(MateStage::Exists, _)])
                        }
                        MateStage::MainLine => {
                            matches!(stages.last(), Some((MateStage::Shortest, _)))
                        }
                        MateStage::Shortest => unreachable!(),
                    };
                    if reject_now {
                        stop.store(true, Ordering::Relaxed);
                    }
                }),
            )
            .unwrap();
        let stages = stages.into_inner();
        assert!(!stages.iter().any(|&(stage, _)| stage == reject));
        match reject {
            MateStage::Exists => {
                assert!(stages.is_empty());
                assert_eq!(result.verified_status(), MateStatus::Unknown);
                assert_eq!(result.verification_status(), VerificationStatus::Incomplete);
                assert_eq!(result.reason(), Some(MateReason::Stopped));
                assert_eq!(result.shortest(), MateShortest::NotRequested);
                assert_eq!(result.upper_bound(), None);
                assert_eq!(result.upper_bound_moves(), None);
                assert!(result.moves().is_empty());
            }
            MateStage::UpperBound => {
                let [(MateStage::Exists, previous)] = stages.as_slice() else {
                    panic!("{stages:?}");
                };
                assert_eq!(
                    result.shortest(),
                    MateShortest::UpperBound(MateReason::Stopped)
                );
                assert_upper_bound(&game, &result, *previous);
            }
            MateStage::MainLine => {
                assert_eq!(stages.last(), Some(&(MateStage::Shortest, 3)));
                assert_eq!(result.shortest(), MateShortest::Exact(3));
                assert_eq!(
                    result.main_line(),
                    MateMainLine::UpperBound(MateReason::Stopped)
                );
                assert_upper_bound(&game, &result, 3);
            }
            MateStage::Shortest => unreachable!(),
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
                &game,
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
        assert_eq!(result.upper_bound_moves(), None);
    }
}

mod rules;
