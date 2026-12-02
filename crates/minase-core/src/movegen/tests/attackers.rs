//! `Position::attackers_to_by`の契約テスト。
//!
//! 期待値は[`Position::attackers_to_by`]の契約である、
//! [`piece_control_with_occupancy`]による駒別利きとの同値関係から導く。

use crate::board::{BOARD_SQUARE_COUNT, Bitboard, Square};
use crate::piece::{Color, PieceKind};
use crate::position::Position;
use crate::test_util::{bench_positions, position, sampled_random_positions};

use super::msq;

fn assert_attackers_match_piece_controls(position: &Position, occupied: Bitboard) {
    for color in Color::ALL {
        let mut expected = [Bitboard::EMPTY; BOARD_SQUARE_COUNT];
        for from in position.pieces_of(color) & occupied {
            let kind = position.piece_at(from).unwrap().kind().unwrap();
            for target in Position::piece_control_with_occupancy(occupied, color, kind, from) {
                expected[target.dense_index()].set(from);
            }
        }
        for target in Square::all() {
            assert_eq!(
                position.attackers_to_by(color, target, occupied),
                expected[target.dense_index()],
                "{color:?} {target:?} {occupied:?}",
            );
        }
    }
}

/// 各規則の到達局面と仮想占有で、各色の逆引き集合と駒別の利きの同値を全升で検査する。
#[test]
fn attackers_to_by_matches_piece_control_on_reference_positions() {
    let positions = bench_positions().into_iter().chain(
        super::rule_variants()
            .into_iter()
            .flat_map(sampled_random_positions),
    );

    for position in positions {
        let occupied = position.occupied();
        let mut without_first = occupied;
        if let Some(first) = occupied.lsb() {
            without_first.clear(first);
        }
        let without_every = |step| {
            Bitboard::from_squares(
                occupied
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, s)| (i % step != 0).then_some(s)),
            )
        };
        for mask in [occupied, without_first, without_every(3), without_every(5)] {
            assert_attackers_match_piece_controls(&position, mask);
        }
    }
}

/// 走りは仮想占有で遮られても、その升に実際の自駒がなければ攻撃駒に含めない。
/// 固定利きと獅子の跳びは、その遮蔽の影響を受けない。
#[test]
fn attackers_to_by_respects_real_and_virtual_blockers() {
    let target = msq(6, 5);
    let rook = msq(6, 10);
    let enemy = msq(6, 7);
    let gold = msq(5, 5);
    let lion = msq(4, 6);
    let board = position(
        Color::Black,
        &[
            (rook, Color::Black, PieceKind::Rook),
            (enemy, Color::White, PieceKind::Rook),
            (gold, Color::Black, PieceKind::GoldGeneral),
            (lion, Color::Black, PieceKind::Lion),
        ],
    );
    let mut occupied = board.occupied();
    let fixed_and_special = Bitboard::from_squares([gold, lion]);
    assert_eq!(
        board.attackers_to_by(Color::Black, target, occupied),
        fixed_and_special
    );

    occupied.clear(enemy);
    assert_eq!(
        board.attackers_to_by(Color::Black, target, occupied),
        fixed_and_special | Bitboard::from_square(rook)
    );

    occupied.set(msq(6, 8));
    assert_eq!(
        board.attackers_to_by(Color::Black, target, occupied),
        fixed_and_special
    );
}

/// 第9・12条。歩兵の固定利き、飛車の遮蔽、獅子の跳びを全到達升で照合する。
#[test]
fn articles_9_and_12_piece_control_covers_fixed_sliding_and_two_stage_destinations() {
    let fixed = position(Color::Black, &[(msq(6, 6), Color::Black, PieceKind::Pawn)]);
    assert_eq!(
        fixed.piece_control(msq(6, 6)),
        Bitboard::from_square(msq(6, 5))
    );

    let sliding = position(
        Color::Black,
        &[
            (msq(6, 6), Color::Black, PieceKind::Rook),
            (msq(6, 3), Color::Black, PieceKind::Pawn),
            (msq(6, 9), Color::White, PieceKind::Pawn),
        ],
    );
    assert_eq!(
        sliding.piece_control(msq(6, 6)),
        rook_control_with_blockers()
    );

    let lion = position(Color::Black, &[(msq(6, 6), Color::Black, PieceKind::Lion)]);
    let expected = Bitboard::from_squares(
        (4..=8)
            .flat_map(|rank| (4..=8).map(move |file| msq(file, rank)))
            .filter(|&s| s != msq(6, 6)),
    );
    assert_eq!(lion.piece_control(msq(6, 6)), expected);
}

// 第7条: 飛車は各方向の最初の遮蔽升を含み、それより先には利かない。
fn rook_control_with_blockers() -> Bitboard {
    Bitboard::from_squares(
        (1..=12)
            .filter(|&file| file != 6)
            .map(|file| msq(file, 6))
            .chain((3..=9).filter(|&rank| rank != 6).map(|rank| msq(6, rank))),
    )
}

/// 占有と仮想の駒を指定する公開関数は、空升からも遮蔽を考慮した疑似利きを返す。
#[test]
fn article_7_piece_control_with_occupancy_accepts_a_hypothetical_piece() {
    let board = position(
        Color::Black,
        &[
            (msq(6, 3), Color::Black, PieceKind::Pawn),
            (msq(6, 9), Color::White, PieceKind::Pawn),
        ],
    );
    let control = Position::piece_control_with_occupancy(
        board.occupied(),
        Color::Black,
        PieceKind::Rook,
        msq(6, 6),
    );

    assert_eq!(control, rook_control_with_blockers());
}

/// 空升から駒別疑似利きを求めるのは呼び出し側の誤りとして拒否する。
#[test]
fn piece_control_rejects_empty_square() {
    let board = position(Color::Black, &[(msq(6, 6), Color::Black, PieceKind::King)]);
    assert!(std::panic::catch_unwind(|| board.piece_control(msq(5, 5))).is_err());
}
