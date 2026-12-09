use super::record_opening_candidate;
use minase_core::notation::sfen::{SfenError, parse_extended_sfen};
use minase_core::{Position, Rules};

#[test]
fn keeps_balanced_openings_in_order_with_position_state() {
    let initial = Position::initial();
    // 後手の歩が7fで獅子を取った直後の局面（第15条）。
    let after_lion_capture = parse_extended_sfen(
        "5k6/12/12/12/12/5p6/12/12/12/12/12/6K5 b 7f 61",
        Rules::JCSA.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let mut score_exclusions = 0;
    let mut retained = Vec::new();
    for (ply, position, score) in [
        (40, &initial, -500),
        (60, &after_lion_capture, 500),
        (80, &initial, -501),
        (100, &initial, 501),
    ] {
        record_opening_candidate(ply, position, score, &mut score_exclusions, &mut retained)
            .unwrap();
    }

    assert_eq!(score_exclusions, 2);
    assert_eq!(retained.len(), 2);
    for ((ply, sfen), (expected_ply, next_move, position)) in retained
        .iter()
        .zip([(40, 41, initial), (60, 61, after_lion_capture)])
    {
        assert_eq!(*ply, expected_ply);
        let setup = parse_extended_sfen(sfen, Rules::JCSA.moves).unwrap();
        assert_eq!(setup.next_move_number(), next_move);
        assert_eq!(setup.restore_position().unwrap(), position);
    }
}

#[test]
fn returns_invalid_move_number_for_an_opening_beyond_the_sfen_limit() {
    let mut score_exclusions = 0;
    let mut retained = Vec::new();
    let result = record_opening_candidate(
        9999,
        &Position::initial(),
        0,
        &mut score_exclusions,
        &mut retained,
    );

    assert_eq!(result, Err(SfenError::InvalidMoveNumber));
    assert!(retained.is_empty());
    assert_eq!(score_exclusions, 0);
}
