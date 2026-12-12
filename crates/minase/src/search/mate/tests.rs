use std::sync::atomic::{AtomicU32, Ordering};

use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{Color, PieceCode, PieceKind, Rules};

use super::*;
use crate::search::alphabeta::royal::{
    captured_last_royal, captures_all_royals, captures_last_royal,
};

struct NoAdvice;

impl Advice for NoAdvice {
    fn lookup(&mut self, _: &minase_core::Position, _: Move) -> Option<(Claim, u32)> {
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

mod rules;
