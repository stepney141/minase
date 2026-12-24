//! 期待値はA型の行番号、出力倍率、所有者から見た区分と回帰式から手計算する。

use super::*;
use minase::eval::features::FEATURE_COUNT;
use minase_core::{
    Color::{Black, White},
    PieceCode, PieceKind,
    test_util::{position, position_from_codes, sq},
};

#[test]
fn direct_interpolates_but_layer_stack_uses_one_table() {
    use PieceKind::{Bishop, King};
    // 玉は左右対称で相殺。角行は9番目（0始まり）、6段目、端の筋。
    let pieces = [
        (sq(5, 0), Black, King),
        (sq(6, 11), White, King),
        (sq(0, 5), Black, Bishop),
    ];
    let mut theta = [0.0; PARAMETERS];
    theta[9 * 7 + 5] = 100.0;
    theta[21 * 7 + 9 * 6 + 5] = -10.0;
    let phase = |p: &Position| Features::new(p, Layout::Direct).correction(&theta);
    let p = position(Black, &pieces);
    assert_eq!(phase(&p), 1.0);
    assert_eq!(phase(&position(White, &pieces)), -1.0);
    assert_eq!(phase(&position(Black, &pieces[1..])), 0.0);
    assert_eq!(
        Features::new(&p, Layout::LayerStack(128)).correction(&theta),
        90.0
    );
    assert_eq!(Features::new(&Position::initial(), Layout::Direct).q, 90.0);
}

#[test]
fn deltas_follow_owner_rank_reflection_and_round_to_even() {
    // 龍馬は11番目。自陣から7段目とそれ以遠を共通とする。
    let mut theta = [0.0; PARAMETERS];
    theta[11 * 7 + 6] = 0.3125;
    theta[21 * 7 + 11 * 6 + 5] = 0.125;
    let d = by_square(&theta, Layout::Direct).unwrap();
    let l = by_square(&theta, Layout::LayerStack(32)).unwrap();
    let mut expected = [0; FEATURE_COUNT];
    let mut other = [0; FEATURE_COUNT];
    for owner in 0..2 {
        let sign = 1 - 2 * owner as i32;
        for rank in 0..12 {
            let far = if owner == 0 { rank >= 6 } else { rank < 6 };
            for file in 0..12 {
                let row = (owner * 47 + 37) * 144 + rank * 12 + file;
                let edge = file == 0 || file == 11;
                // 2.5 → 2、3.5 → 4。負側は符号を反転する。
                expected[row] = sign
                    * match (far, edge) {
                        (true, true) => 4,
                        (true, false) => 2,
                        (false, true) => 1,
                        (false, false) => 0,
                    };
                other[row] = sign * (i32::from(far) * 10 + i32::from(edge) * 4);
            }
        }
    }
    assert_eq!(*d, expected);
    assert_eq!(*l, other);
    theta[11 * 7 + 6] = f64::MAX;
    assert!(matches!(
        by_square(&theta, Layout::Direct),
        Err(Error::Range("DragonHorse", _))
    ));

    theta[21 * 7 + 11 * 6 + 5] = 0.0;
    let horse = PieceCode::new(Black, PieceKind::DragonHorse).unwrap();
    let row = minase::eval::features::feature_index(Black, horse, sq(5, 6));
    // 相手側では符号を反転するので、両側に収まる境界は±2,147,483,647。
    for boundary in [-i32::MAX, i32::MAX] {
        theta[11 * 7 + 6] = f64::from(boundary) / 8.0;
        let deltas = by_square(&theta, Layout::Direct).unwrap();
        assert_eq!(deltas[row], boundary);
    }
    for outside in [-2_147_483_648.0, 2_147_483_648.0] {
        theta[11 * 7 + 6] = outside / 8.0;
        let result = by_square(&theta, Layout::Direct);
        assert!(
            matches!(result, Err(Error::Range("DragonHorse", actual)) if actual == outside),
            "{outside}: expected Range for DragonHorse"
        );
    }
}

#[test]
fn counts_both_horses_in_owner_coordinates_without_promoted_bishop() {
    let p = position_from_codes(
        White,
        &[
            (
                sq(11, 0),
                PieceCode::new(Black, PieceKind::DragonHorse).unwrap(),
            ),
            (
                sq(1, 9),
                PieceCode::new(White, PieceKind::DragonHorse).unwrap(),
            ),
            (
                sq(3, 4),
                PieceCode::new_promoted(Black, PieceKind::DragonHorse).unwrap(),
            ),
        ],
    );
    let mut c = [0; 144];
    for ply in [16, 19, 20, 21, 24, 60, 96, 97, 100] {
        count_horses(&mut c, ply, &p);
    }
    let mut expected = [0; 144];
    expected[0] = 4;
    expected[14] = 4;
    assert_eq!(c, expected);
}

#[test]
fn horse_average_uses_exact_weighted_integer_rounding_and_only_changes_horses() {
    // 1筋の自陣最下段と2段目。1票差は倍精度浮動小数点では失われる。
    let m = 1_u64 << 56;
    for (x, y, a, b, mean) in [
        (2, 3, 1, 1, 2),
        (2, 3, m, m + 1, 3),
        (-3, -4, 3, 3, -4),
        (-3, -4, 3, 2, -3),
    ] {
        let mut c = [0; 144];
        c[0] = a;
        c[1] = b;
        let mut d = [25; FEATURE_COUNT];
        d[37 * 144 + 11] = x;
        d[37 * 144 + 23] = y;
        let actual = HorseCounts::new(c).unwrap().apply(&mut d);
        assert_eq!(actual, mean);
        for (row, chunk) in d.as_chunks::<144>().0.iter().enumerate() {
            let expected = match row {
                37 => mean,
                84 => -mean,
                _ => 25,
            };
            assert!(chunk.iter().all(|&value| value == expected), "row {row}");
        }
    }
    assert!(matches!(HorseCounts::new([0; 144]), Err(Error::NoHorses)));
}

#[test]
fn only_promotions_to_lion_or_free_king_contribute_to_the_unpromoted_state() {
    use PieceKind::{DragonHorse, FreeKing, GoldGeneral, Lion};
    // 龍馬の状態に成角を数えず、と金も対象外。麒麟成りと鳳凰成りは各1枚。
    let board = position_from_codes(
        Black,
        &[
            (sq(11, 0), PieceCode::new_promoted(Black, Lion).unwrap()),
            (sq(5, 10), PieceCode::new_promoted(White, FreeKing).unwrap()),
            (
                sq(4, 5),
                PieceCode::new_promoted(Black, DragonHorse).unwrap(),
            ),
            (
                sq(3, 6),
                PieceCode::new_promoted(White, GoldGeneral).unwrap(),
            ),
        ],
    );
    let f = Features::new(&board, Layout::LayerStack(32));
    // 奔王は行0の自陣2段目・中央。獅子は行2の自陣最下段・端。
    assert_eq!(
        f.counts.as_ref(),
        &[(1, -1.0), (14, 1.0), (147, -1.0), (164, 1.0)]
    );
}
