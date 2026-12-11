use std::sync::atomic::{AtomicU32, Ordering};

use minase_core::test_util::{position, position_from_codes, sq};
use minase_core::{Color, PieceCode, PieceKind, Rules};

use super::*;
use crate::search::alphabeta::royal::{
    captured_last_royal, captures_all_royals, captures_last_royal,
};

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
