use minase_core::{PieceKind, PositionBuilder, test_util::sq};

use super::*;

fn position(side: Color, code: PieceCode, extra: bool, deferred: bool) -> Position {
    let mut builder = PositionBuilder::new(side);
    for (square, owner) in [(sq(0, 0), Color::Black), (sq(11, 11), Color::White)] {
        builder
            .put(square, PieceCode::new(owner, PieceKind::King).unwrap())
            .unwrap();
    }
    let square = sq(4, 8);
    builder.put(square, code).unwrap();
    if extra {
        builder
            .put(
                sq(9, 9),
                PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
            )
            .unwrap();
    }
    if deferred {
        builder.mark_promotion_deferred(square).unwrap();
    }
    builder.finish().unwrap()
}

#[test]
fn article_24_1_full_identity_distinguishes_board_and_state_without_relying_on_the_key() {
    let gold = PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap();
    let original = position(Color::Black, gold, false, false);
    let packed = PackedPosition::new(&original);
    assert!(packed.matches(&original));
    let mut lion_trigger = original.clone();
    lion_trigger.set_lion_capture(Some(sq(6, 6))).unwrap();
    for (changed, different) in [
        (
            "piece kind",
            position(
                Color::Black,
                PieceCode::new(Color::Black, PieceKind::SilverGeneral).unwrap(),
                false,
                false,
            ),
        ),
        (
            "piece owner",
            position(
                Color::Black,
                PieceCode::new(Color::White, PieceKind::GoldGeneral).unwrap(),
                false,
                false,
            ),
        ),
        (
            "promoted bit of a gold general",
            position(
                Color::Black,
                PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
                false,
                false,
            ),
        ),
        ("occupancy", position(Color::Black, gold, true, false)),
        ("side to move", position(Color::White, gold, false, false)),
        ("lion capture trigger", lion_trigger),
        (
            "deferred promotion",
            position(Color::Black, gold, false, true),
        ),
    ] {
        assert_ne!(original, different, "fixture must differ in {changed}");
        assert!(!packed.matches(&different), "ignored {changed}");
    }
}
