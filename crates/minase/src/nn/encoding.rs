//! Encoding of chu shogi positions into 159 binary network input planes.

use std::num::NonZeroUsize;

use super::control::{CONTROL_PLANES, encode_control};
use super::{NnError, Query, relative_square};
use crate::eval::features::{PIECE_STATE_COUNT, piece_state};
use minase_core::{BOARD_SQUARE_COUNT, Position};

/// Number of input planes (`159`): 94 piece planes, 1 lion capture trigger plane, and 64
/// pseudo-attack control planes.
pub const INPUT_PLANES: usize = 95 + CONTROL_PLANES;
/// Total number of input elements per position (`159 * 144 = 22,896`).
pub const INPUT_SIZE: usize = INPUT_PLANES * BOARD_SQUARE_COUNT;

pub(super) fn batch_input_len(max_batch: NonZeroUsize) -> Result<usize, NnError> {
    let max = max_batch.get();
    max.checked_mul(INPUT_SIZE)
        .ok_or(NnError::InvalidMaxBatch { max })
}

// 最大バッチ分の入力バッファを確保する。
pub(crate) fn allocate_input(max_batch: NonZeroUsize) -> Result<Vec<u8>, NnError> {
    let len = batch_input_len(max_batch)?;
    let mut input = Vec::new();
    input
        .try_reserve_exact(len)
        .map_err(|source| NnError::AllocateInput {
            max: max_batch.get(),
            source,
        })?;
    input.resize(len, 0);
    Ok(input)
}

// 入力バッファの先頭に依頼順で符号化し、使った部分だけを返す。
pub(crate) fn encode_batch<'a>(
    queries: &[Query<'_>],
    buffer: &'a mut [u8],
) -> Result<&'a [u8], NnError> {
    let bytes = buffer.len();
    let input = queries
        .len()
        .checked_mul(INPUT_SIZE)
        .and_then(|len| buffer.get_mut(..len))
        .ok_or(NnError::EncodedInputLength {
            queries: queries.len(),
            bytes,
        })?;
    for (query, row) in queries.iter().zip(input.as_chunks_mut::<INPUT_SIZE>().0) {
        encode(query.position, row);
    }
    Ok(input)
}

// 規則参照:
// - 先獅子（chu-shogi.md 第15条）は面94で符号化する。
// - 成り権の保留を追跡する規則（chu-shogi.md 第30条のpromotion:one-move-recovery、promotion:zone-with-entry-delay、deferred-pawn-last-rank-only）および既出局面の再現を禁じる
//   反復の規則（第31条のrepetition:forbid-any、repetition:forbid-fourth）は159面へ符号化しない。
// 設計根拠: `docs/adr/search-all-rule-codes-in-mcts-without-encoding-deferred-promotion.md`

/// Encodes `position` from the side-to-move perspective into 159 binary planes, overwriting `out`.
///
/// The buffer uses `[plane][square]` row-major layout with element index
/// `plane * 144 + relative_square`. For [`Color::Black`](minase_core::Color::Black),
/// `relative_square` equals [`Square::dense_index`](minase_core::Square::dense_index). For
/// [`Color::White`](minase_core::Color::White), the board is rotated 180 degrees so that
/// `relative_square = 143 - dense_index`, inverting both file and rank. Every element of `out` is
/// zeroed before active squares are marked with `1`, so every written byte is `0` or `1`.
///
/// # Plane Layout
///
/// - **Planes `0..94` (piece occupancy, 47 states per side)**:
///   Each occupied square activates plane `relative_side * 47 + state`, where `relative_side` is
///   `0` for the side to move and `1` for the opponent. The 47 piece states combine piece kind and
///   current promotability:
///   - States `0..29` represent pieces that cannot promote (either already promoted or inherently
///     non-promotable kinds such as [`PieceKind::King`](minase_core::PieceKind::King),
///     [`PieceKind::FreeKing`](minase_core::PieceKind::FreeKing), and
///     [`PieceKind::Lion`](minase_core::PieceKind::Lion)), indexed by
///     [`PieceKind::index`](minase_core::PieceKind::index).
///   - States `29..47` represent unpromoted, promotable pieces for the 18 starting kinds that can
///     promote, assigned sequentially in [`PieceKind::ALL`](minase_core::PieceKind::ALL) order
///     (`Pawn` = `29`, `GoBetween` = `30`, `Lance` = `31`, `ReverseChariot` = `32`,
///     `SideMover` = `33`, `VerticalMover` = `34`, `Bishop` = `35`, `Rook` = `36`,
///     `DragonHorse` = `37`, `DragonKing` = `38`, `DrunkElephant` = `39`,
///     `FerociousLeopard` = `40`, `BlindTiger` = `41`, `CopperGeneral` = `42`,
///     `SilverGeneral` = `43`, `GoldGeneral` = `44`, `Kirin` = `45`, `Phoenix` = `46`).
/// - **Plane `94` (lion capture trigger square)**:
///   Marks the relative square of [`Position::lion_capture_square`] with `1` when the immediately
///   preceding move captured an opponent lion with a non-lion piece. Together with the board state,
///   this square determines prohibited lion counter-captures under the
///   [chu shogi rules](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md).
/// - **Planes `95..159` (pseudo-attack control and attacker counts, 32 planes per side)**:
///   Relative side `r` (`0` for the side to move, `1` for the opponent) occupies planes
///   `95 + 32 * r .. 95 + 32 * (r + 1)`:
///   - Planes `95 + 32 * r + k` (`k` in `0..29`) mark squares controlled by at least one piece of
///     side `r` whose current [`PieceKind::index`](minase_core::PieceKind::index) is `k`.
///   - Planes `95 + 32 * r + 29 + (c - 1)` (`c` in `1..=3`) mark squares controlled by at least
///     `c` distinct pieces of side `r`.
///
///   Control follows [`Position::piece_control_with_occupancy`]: friendly-occupied squares are
///   included, lion capture restrictions are not checked, and multiple paths from the same piece
///   count as one attacker.
///
/// # Omitted Rule State
///
/// Deferred promotion markers ([`Position::promotion_deferred`]), move history, and repetition
/// counts are not encoded. Two positions that differ only in deferred promotion or repetition
/// history produce identical 159-plane tensors, so legal moves must always be obtained from
/// [`minase_core::MoveGenerator`] and [`minase_core::Game`] rather than inferred from the network.
/// The 159 planes determine the next legal moves on their own only under rule sets that neither
/// track deferred promotion nor prohibit repeating prior positions.
///
/// # Panics
///
/// Panics if `out.len() != INPUT_SIZE`.
///
/// # Examples
///
/// ```
/// use minase::nn::{INPUT_SIZE, encode};
/// use minase_core::{BOARD_SQUARE_COUNT, Position};
///
/// let pos = Position::initial();
/// let mut input = vec![0u8; INPUT_SIZE];
/// encode(&pos, &mut input);
///
/// assert!(input.iter().all(|&b| b == 0 || b == 1));
/// // Planes 0..94 contain one active square for each of the 92 starting pieces.
/// let piece_ones: usize = input[..94 * BOARD_SQUARE_COUNT]
///     .iter()
///     .map(|&b| usize::from(b))
///     .sum();
/// assert_eq!(piece_ones, 92);
/// // Plane 94 is empty in the starting position because no lion has been captured.
/// let lion_trigger = &input[94 * BOARD_SQUARE_COUNT..95 * BOARD_SQUARE_COUNT];
/// assert!(lion_trigger.iter().all(|&b| b == 0));
/// ```
pub fn encode(position: &Position, out: &mut [u8]) {
    assert_eq!(out.len(), INPUT_SIZE);
    out.fill(0);
    let side = position.side_to_move();
    for square in position.occupied() {
        let piece = position
            .piece_at(square)
            .expect("occupied square has a piece");
        let opponent = usize::from(piece.color() != Some(side));
        let plane = opponent * PIECE_STATE_COUNT + piece_state(piece);
        out[plane * BOARD_SQUARE_COUNT + relative_square(square, side)] = 1;
    }
    if let Some(square) = position.lion_capture_square() {
        out[94 * BOARD_SQUARE_COUNT + relative_square(square, side)] = 1;
    }
    encode_control(position, &mut out[95 * BOARD_SQUARE_COUNT..]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nn::test_support::{random_positions, rotate};
    use minase_core::test_util::{position, sq};
    use minase_core::{Color, Move, MoveGenerator, PieceCode, PieceKind, PositionBuilder};

    // [`encode`]の契約: バッファを消去し、後手番では両座標を反転し、先獅子を面94へ置く。
    #[test]
    fn encoding_clears_buffer_and_rotates_both_coordinates() {
        let mut builder = PositionBuilder::new(Color::White);
        builder
            .put(
                sq(2, 3),
                PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
            )
            .unwrap();
        builder
            .put(
                sq(9, 8),
                PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
            )
            .unwrap();
        let mut position = builder.finish().unwrap();
        position.set_lion_capture(Some(sq(5, 7))).unwrap();
        let mut input = vec![7; INPUT_SIZE];
        encode(&position, &mut input);
        let active: Vec<_> = input[..95 * BOARD_SQUARE_COUNT]
            .iter()
            .enumerate()
            .filter_map(|(i, &value)| (value != 0).then_some((i, value)))
            .collect();
        assert_eq!(
            active,
            vec![(29 * 144 + 105, 1), (64 * 144 + 38, 1), (94 * 144 + 54, 1)]
        );
        assert!(input.iter().all(|&value| value == 0 || value == 1));
        encode(&Position::empty(Color::Black), &mut input);
        assert!(input.iter().all(|&value| value == 0));
    }

    /// 盤と先獅子の升を180度回転し、手番と駒の色を交換する。
    fn rotate_and_swap_colors(position: &Position) -> Position {
        let mut builder = PositionBuilder::new(position.side_to_move().opposite());
        for square in position.occupied() {
            let piece = position.piece_at(square).unwrap();
            let color = piece.color().unwrap().opposite();
            let kind = piece.kind().unwrap();
            let rotated = if piece.is_promoted() {
                PieceCode::new_promoted(color, kind)
            } else {
                PieceCode::new(color, kind)
            }
            .unwrap();
            builder.put(rotate(square), rotated).unwrap();
        }
        let mut rotated = builder.finish().unwrap();
        rotated
            .set_lion_capture(position.lion_capture_square().map(rotate))
            .unwrap();
        rotated
    }

    // [`encode`]の契約: 後手番の入力は、180度回転と陣営交換をした先手番の入力に等しい。
    #[test]
    fn white_inputs_match_rotation_with_colors_swapped_in_random_games() {
        let mut white_input = vec![0; INPUT_SIZE];
        let mut black_input = vec![0; INPUT_SIZE];
        let mut checked_positions = 0;
        for mut position in random_positions()
            .into_iter()
            .filter(|position| position.side_to_move() == Color::White)
        {
            // 先獅子の自然発生に依存せず、その面の回転も各盤面で確かめる。
            let trigger = position.pieces_of(Color::Black).into_iter().next();
            position.set_lion_capture(trigger).unwrap();
            encode(&position, &mut white_input);
            encode(&rotate_and_swap_colors(&position), &mut black_input);
            assert_eq!(white_input, black_input);
            checked_positions += 1;
        }
        assert!(checked_positions >= 100);
    }

    // [`encode`]の契約: 第30条promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-onlyの保留だけが違う局面は同じ159面になる。
    #[test]
    fn deferred_promotion_is_not_encoded() {
        let without_deferred = position(Color::White, &[(sq(4, 8), Color::Black, PieceKind::Pawn)]);
        assert!(without_deferred.promotion_deferred().is_empty());
        let mut expected = vec![0; INPUT_SIZE];
        encode(&without_deferred, &mut expected);
        for codes in [
            "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard",
            "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard",
            "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:standard",
        ] {
            let rules = codes.parse::<minase_core::Rules>().unwrap();
            let generator = MoveGenerator::new(rules.moves);
            let mut position = position(Color::Black, &[(sq(4, 7), Color::Black, PieceKind::Pawn)]);
            position
                .try_make_move(
                    Move {
                        from: sq(4, 7),
                        mid: None,
                        to: sq(4, 8),
                        promote: false,
                    },
                    &generator,
                )
                .unwrap();
            assert!(!position.promotion_deferred().is_empty());
            let mut input = vec![0; INPUT_SIZE];
            encode(&position, &mut input);
            assert_eq!(input, expected);
            let active: Vec<_> = input[..95 * BOARD_SQUARE_COUNT]
                .iter()
                .enumerate()
                .filter_map(|(index, &value)| (value != 0).then_some((index, value)))
                .collect();
            // 後手から見た相手の不成歩兵は面76、(4,8)の回転先(7,3)は升43。
            assert_eq!(active, [(76 * 144 + 43, 1)]);
        }
    }
}
