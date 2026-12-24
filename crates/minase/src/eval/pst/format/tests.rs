use super::*;
use crate::eval::pst::tests::{alternative_piece_values, reachable_piece_states};

#[test]
fn piece_value_array_distinguishes_range_nonpositive_and_royal_errors() {
    // MNPT v3: highest non-royal value (610) + pawn value (101) = 711.
    let base = alternative_piece_values();
    assert_eq!(validate_piece_values(&base), Ok(()));

    for (state, value) in (0..PIECE_STATE_COUNT)
        .flat_map(|state| [-1, 29_000].map(|value| (state, value)))
        .chain([(0, i32::MIN), (0, i32::MAX)])
    {
        let mut values = base;
        values[state] = value;
        assert_eq!(
            validate_piece_values(&values),
            Err(Error::PieceValueOutOfRange { state, value })
        );
    }
    for piece in reachable_piece_states() {
        let kind = piece.kind().unwrap();
        if matches!(kind, PieceKind::King | PieceKind::CrownPrince) {
            continue;
        }
        let mut values = base;
        values[piece_state(piece)] = 0;
        assert_eq!(
            validate_piece_values(&values),
            Err(Error::NonPositivePieceValue {
                kind,
                promoted: piece.is_promoted(),
                value: 0
            })
        );
    }
    for kind in [PieceKind::King, PieceKind::CrownPrince] {
        for actual in [710, 712] {
            let mut values = base;
            values[kind.index()] = actual;
            assert_eq!(
                validate_piece_values(&values),
                Err(Error::InconsistentRoyalValue {
                    kind,
                    expected: 711,
                    actual
                })
            );
        }
    }
}
