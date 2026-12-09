//! 固定した標本で、記録を消した局面の全生成が別に必要な件数を数える。
use core::num::NonZeroU64;
use minase_core::{
    Bitboard, Move, MoveGenerator, MoveRules, PromotionRule, Square, rng::XorShift64,
    test_util::capture_test_positions,
};

use super::{
    assembled, fixtures, parse_square, rebuilt, run_prefix, starting_position, swap_square,
};

fn sort_square(square: Square) -> (u8, u8) {
    (12 - square.file(), 12 - square.rank())
}

#[test]
fn phase0_sample_count() {
    let initial = capture_test_positions();
    assert_eq!(initial.len(), 57);
    let initial_record = initial
        .iter()
        .filter(|position| position.lion_capture_square().is_some())
        .count();
    let fixture_names = [
        "WL1-dest",
        "WL1-mid",
        "WL2-new",
        "WL3-sole",
        "WL3-slider",
        "WL3-value-record",
        "WP-lance-entry",
        "WP-F1",
    ];
    let fixtures = fixtures();
    let generator = MoveGenerator::standard();
    let mut moves = Vec::new();
    let mut recorded = [0; 2];
    for (j, name) in fixture_names.into_iter().enumerate() {
        let fixture = &fixtures[name];
        let mut positions = [false, true].map(|swap| {
            run_prefix(
                starting_position(fixture, swap),
                fixture.prefix,
                swap,
                &generator,
            )
            .unwrap()
        });
        let mut rng = XorShift64::new(NonZeroU64::new(0x5245_4c41_5449_4f4e + j as u64).unwrap());
        for _ in 1..=3 {
            moves.clear();
            generator.generate_moves(&positions[0], &mut moves);
            moves.sort_unstable_by_key(|m| {
                (
                    sort_square(m.from),
                    m.mid.map(sort_square),
                    sort_square(m.to),
                    m.promote,
                )
            });
            let m = moves[(rng.next() % moves.len() as u64) as usize];
            let reflected = Move {
                from: swap_square(m.from),
                mid: m.mid.map(swap_square),
                to: swap_square(m.to),
                ..m
            };
            for (side, mv) in [m, reflected].into_iter().enumerate() {
                positions[side].try_make_move(mv, &generator).unwrap();
                recorded[side] += usize::from(positions[side].lion_capture_square().is_some());
            }
        }
    }
    println!(
        "SAMPLE\tbase 114\tbase_record {}\twitness_derived 48\twitness_derived_record {}",
        2 * initial_record,
        recorded.iter().sum::<usize>()
    );
}

#[test]
fn phase0_square_transform_preserves_other_rights() {
    let generator = MoveGenerator::new(MoveRules {
        promotion: PromotionRule::P1,
        ..MoveRules::standard()
    });
    for swap in [false, true] {
        let d0 = assembled("b", "P6e P7e R10h n10f");
        let start = rebuilt(&d0, None, None, swap);
        let p = run_prefix(start, "6e6d 12a12b 7e7d 12b12a 10h10f", swap, &generator).unwrap();
        let x = parse_square("6d", swap);
        let other = parse_square("7d", swap);
        let record = Some(parse_square("10f", swap));
        assert_eq!(
            p.promotion_deferred(),
            Bitboard::from_square(x) | Bitboard::from_square(other)
        );
        let mut reduced = rebuilt(&p, Some(x), None, false);
        assert!(reduced.piece_at(x).is_none());
        assert_eq!(reduced.side_to_move(), p.side_to_move());
        assert_eq!(reduced.promotion_deferred(), Bitboard::from_square(other));
        assert_eq!(reduced.lion_capture_square(), record);
        reduced.set_lion_capture(None).unwrap();
        assert_eq!(reduced.promotion_deferred(), Bitboard::from_square(other));
        assert_eq!(reduced.lion_capture_square(), None);
    }
}
