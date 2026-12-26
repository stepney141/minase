use minase_core::{Position, PositionBuilder, test_util::sq};

use super::*;

fn score(position: &Position, attacker: Color) -> FinishScore {
    finish_score(
        position
            .occupied()
            .into_iter()
            .map(|square| (square, position.piece_at(square).unwrap())),
        attacker,
    )
}

#[test]
fn articles_17_and_19_finish_values_use_base_kind_and_actual_promotion() {
    let mut builder = PositionBuilder::new(Color::White);
    let deferred = sq(3, 8);
    for (square, code) in [
        (
            sq(1, 1),
            PieceCode::new_promoted(Color::Black, PieceKind::CrownPrince).unwrap(),
        ),
        (
            sq(2, 2),
            PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
        ),
        (
            deferred,
            PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap(),
        ),
        (
            sq(4, 4),
            PieceCode::new(Color::White, PieceKind::Lance).unwrap(),
        ),
        (
            sq(5, 5),
            PieceCode::new(Color::White, PieceKind::King).unwrap(),
        ),
    ] {
        builder.put(square, code).unwrap();
    }
    builder.mark_promotion_deferred(deferred).unwrap();
    let position = builder.finish().unwrap();
    assert_eq!(
        score(&position, Color::Black),
        FinishScore(5, 40, Reverse(45 + 7 + 16), 6 + 42)
    );
    assert_eq!(
        score(&position, Color::White),
        FinishScore(5, 40, Reverse(6 + 42), 45 + 7 + 16)
    );
}

#[test]
fn article_17_finish_piece_values_follow_the_examination_handbook_table() {
    use PieceKind::*;

    for (kind, promoted, value) in [
        (Pawn, false, 2),
        (GoBetween, false, 4),
        (Lance, false, 6),
        (ReverseChariot, false, 8),
        (FerociousLeopard, false, 10),
        (CopperGeneral, false, 12),
        (SilverGeneral, false, 14),
        (GoldGeneral, false, 16),
        (BlindTiger, false, 18),
        (SideMover, false, 20),
        (VerticalMover, false, 22),
        (Bishop, false, 24),
        (Rook, false, 26),
        (DragonHorse, false, 28),
        (DragonKing, false, 30),
        (Kirin, false, 32),
        (Phoenix, false, 34),
        (FreeKing, false, 36),
        (Lion, false, 38),
        (DrunkElephant, false, 40),
        (King, false, 42),
        (GoldGeneral, true, 7),
        (DrunkElephant, true, 9),
        (WhiteHorse, true, 11),
        (Whale, true, 13),
        (Bishop, true, 15),
        (SideMover, true, 17),
        (VerticalMover, true, 19),
        (Rook, true, 21),
        (FlyingStag, true, 23),
        (FreeBoar, true, 25),
        (FlyingOx, true, 27),
        (DragonHorse, true, 29),
        (DragonKing, true, 31),
        (HornedFalcon, true, 33),
        (SoaringEagle, true, 35),
        (Lion, true, 37),
        (FreeKing, true, 39),
        (CrownPrince, true, 45),
    ] {
        let mut builder = PositionBuilder::new(Color::Black);
        let code = if promoted {
            PieceCode::new_promoted(Color::Black, kind)
        } else {
            PieceCode::new(Color::Black, kind)
        }
        .unwrap();
        builder.put(sq(5, 5), code).unwrap();
        assert_eq!(
            score(&builder.finish().unwrap(), Color::Black),
            FinishScore(1, 1, Reverse(value), 0),
            "{kind:?}, promoted={promoted}"
        );
    }
}

#[test]
fn finish_bounds_cover_exactly_the_occupied_rectangle_near_every_board_edge() {
    for (a, b, area) in [
        (sq(0, 1), sq(2, 4), 12),
        (sq(10, 1), sq(11, 4), 8),
        (sq(1, 0), sq(4, 2), 12),
        (sq(1, 10), sq(4, 11), 8),
    ] {
        let mut builder = PositionBuilder::new(Color::Black);
        builder
            .put(a, PieceCode::new(Color::Black, PieceKind::King).unwrap())
            .unwrap();
        builder
            .put(b, PieceCode::new(Color::White, PieceKind::Pawn).unwrap())
            .unwrap();
        assert_eq!(
            score(&builder.finish().unwrap(), Color::Black),
            FinishScore(2, area, Reverse(42), 2)
        );
    }
}
