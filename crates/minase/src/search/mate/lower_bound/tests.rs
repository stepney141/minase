use minase_core::{
    Color, PieceCode, PieceKind, PositionBuilder,
    test_util::{position, sq},
};

use super::*;

impl LowerBoundTable {
    pub(in crate::search::mate) fn capacity_for_test(&self) -> (usize, usize) {
        let bytes = self
            .faces
            .iter()
            .map(|face| {
                face.records.capacity() * size_of::<Record>()
                    + face.slots.capacity() * size_of::<u32>()
                    + face.pieces.capacity() * size_of::<PieceCode>()
            })
            .sum();
        (self.max_records, bytes)
    }

    pub(in crate::search::mate) fn for_test(records: usize, pieces: usize) -> Self {
        Self::reserve(records, pieces).unwrap()
    }

    pub(in crate::search::mate) fn is_empty_for_test(&self) -> bool {
        self.faces.iter().all(|face| face.records.is_empty())
    }

    pub(in crate::search::mate) fn is_untouched_for_test(&self) -> bool {
        self.faces.iter().all(|face| face.slots.is_empty())
    }
}

const KEY: u64 = 7; // Deliberately identical for all boards, including those that differ.

fn sparse(piece: PieceCode, extra: bool, deferred: bool, side: Color) -> Position {
    let mut builder = PositionBuilder::new(side);
    let square = sq(4, 8);
    builder.put(square, piece).unwrap();
    if extra {
        builder
            .put(
                sq(0, 0),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            )
            .unwrap();
    }
    if deferred {
        builder.mark_promotion_deferred(square).unwrap();
    }
    builder.finish().unwrap()
}

#[test]
fn article_24_exact_position_match_checks_all_fields_even_under_a_key_collision() {
    let gold = PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap();
    let original = sparse(gold, false, false, Color::Black);
    let mut lion = original.clone();
    lion.set_lion_capture(Some(sq(6, 6))).unwrap();
    let initial = Position::initial();
    assert_eq!(initial.occupied().popcount(), 92);
    let mut builder = PositionBuilder::new(Color::Black);
    // Omit one of the two black go-betweens in the initial array.
    for square in initial
        .occupied()
        .into_iter()
        .filter(|&square| square != sq(3, 7))
    {
        builder
            .put(square, initial.piece_at(square).unwrap())
            .unwrap();
    }
    let one_piece_missing = builder.finish().unwrap();
    assert_eq!(one_piece_missing.occupied().popcount(), 91);

    for (name, stored, different) in [
        (
            "occupancy",
            &original,
            sparse(gold, true, false, Color::Black),
        ),
        (
            "piece color",
            &original,
            sparse(
                PieceCode::new(Color::White, PieceKind::GoldGeneral).unwrap(),
                false,
                false,
                Color::Black,
            ),
        ),
        (
            "promotion",
            &original,
            sparse(
                PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
                false,
                false,
                Color::Black,
            ),
        ),
        (
            "side to move",
            &original,
            sparse(gold, false, false, Color::White),
        ),
        ("lion capture", &original, lion),
        (
            "deferred promotion",
            &original,
            sparse(gold, false, true, Color::Black),
        ),
        ("initial board", &initial, one_piece_missing),
    ] {
        let mut table = LowerBoundTable::for_test(2, 144);
        table.insert(KEY, stored, Guarantee::Finite(3));
        assert_eq!(table.lookup(KEY, &different), None, "{name}");
        assert_eq!(
            table.lookup(KEY, stored),
            Some(Guarantee::Finite(3)),
            "{name}"
        );
    }
}

#[test]
fn registration_only_raises_the_guarantee_in_either_generation() {
    let first = board(PieceKind::King);
    let mut table = LowerBoundTable::for_test(1, 144);
    table.insert(KEY, &first, Guarantee::Finite(5));
    table.insert(KEY, &first, Guarantee::Finite(4));
    assert_eq!(table.lookup(KEY, &first), Some(Guarantee::Finite(5)));
    // Move the record to the older face before updating it again.
    let second = board(PieceKind::GoldGeneral);
    table.insert(KEY, &second, Guarantee::Finite(1));
    table.insert(KEY, &first, Guarantee::Finite(4));
    assert_eq!(table.lookup(KEY, &first), Some(Guarantee::Finite(5)));
    table.insert(KEY, &first, Guarantee::Finite(6));
    assert_eq!(table.lookup(KEY, &first), Some(Guarantee::Finite(6)));
    table.insert(KEY, &first, Guarantee::Unbounded);
    table.insert(KEY, &first, Guarantee::Finite(7));
    assert_eq!(table.lookup(KEY, &first), Some(Guarantee::Unbounded));
    assert_eq!(table.lookup(KEY, &second), Some(Guarantee::Finite(1)));
}

fn board(kind: PieceKind) -> Position {
    position(Color::Black, &[(sq(4, 5), Color::Black, kind)])
}

#[test]
fn colliding_records_share_one_face_and_lookup_wraps_past_the_last_slot() {
    // Two records per face give four slots; key 7 starts at the last.
    let [a, b, c] = [PieceKind::King, PieceKind::GoldGeneral, PieceKind::Rook].map(board);
    let mut table = LowerBoundTable::for_test(2, 144);
    assert!(table.is_untouched_for_test());
    table.insert(KEY, &a, Guarantee::Finite(2));
    table.insert(KEY, &b, Guarantee::Finite(3));
    assert_eq!(table.lookup(KEY, &a), Some(Guarantee::Finite(2)));
    assert_eq!(table.lookup(KEY, &b), Some(Guarantee::Finite(3)));
    assert_eq!(table.lookup(KEY, &c), None);
    assert!(
        table.faces[1].slots.is_empty(),
        "the unused face must remain untouched"
    );
}

#[test]
fn zero_budget_does_not_retain_records() {
    let position = board(PieceKind::King);
    let mut table = LowerBoundTable::with_budget(0).unwrap();
    table.insert(KEY, &position, Guarantee::Unbounded);
    assert_eq!(table.lookup(KEY, &position), None);
    assert!(table.is_untouched_for_test());
}

#[test]
fn filling_either_record_or_piece_capacity_replaces_only_the_older_face() {
    let boards = [PieceKind::King, PieceKind::GoldGeneral, PieceKind::Rook].map(board);
    // Each board has one piece: the second setup has room for both record headers,
    // but only one byte for their pieces.
    for (records, pieces) in [(1, 144), (2, 1)] {
        let [a, b, c] = &boards;
        let mut table = LowerBoundTable::for_test(records, pieces);
        table.insert(KEY, a, Guarantee::Finite(1));
        table.insert(KEY, b, Guarantee::Finite(2));
        assert_eq!(table.lookup(KEY, a), Some(Guarantee::Finite(1)));
        assert_eq!(table.lookup(KEY, b), Some(Guarantee::Finite(2)));
        table.insert(KEY, c, Guarantee::Finite(3));
        assert_eq!(table.lookup(KEY, a), None);
        assert_eq!(table.lookup(KEY, b), Some(Guarantee::Finite(2)));
        assert_eq!(table.lookup(KEY, c), Some(Guarantee::Finite(3)));
    }
}

#[test]
fn face_budget_reserves_room_for_a_full_board_and_accounts_for_both_index_slots() {
    // 223 cannot hold 80 + 144; 224 can. At 879 the full-board reserve
    // permits 9 headers but the 120-byte rate permits only 7.
    for (budget, expected) in [
        (143, (0, 0)),
        (223, (0, 0)),
        (224, (1, 144)),
        (303, (1, 223)),
        (304, (2, 144)),
        (479, (3, 239)),
        (480, (4, 160)),
        (879, (7, 319)),
    ] {
        assert_eq!(face_capacity(budget), expected, "budget {budget}");
    }
}

#[test]
fn clearing_removes_records_from_both_faces() {
    let a = board(PieceKind::King);
    let b = board(PieceKind::Rook);
    let mut table = LowerBoundTable::for_test(1, 144);
    table.insert(KEY, &a, Guarantee::Unbounded);
    table.insert(KEY, &b, Guarantee::Unbounded);
    table.clear();
    assert_eq!(table.lookup(KEY, &a), None);
    assert_eq!(table.lookup(KEY, &b), None);
    table.insert(KEY, &a, Guarantee::Finite(4));
    assert_eq!(table.lookup(KEY, &a), Some(Guarantee::Finite(4)));
}
