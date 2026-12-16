#[test]
fn all_boundary_keys_follow_history_delta_and_generation_order() {
    use std::cmp::Reverse;
    assert_eq!(std::mem::size_of::<QuietKey>(), 8);
    let mut rows = Vec::new();
    for history in [-1_048_575, -582_982, -582_981, -1, 0, 1, 582_981, 582_982, 1_048_575] {
        for delta in [-16_777_216, -5_898_150, -1, 0, 1, 5_898_150, 16_777_216] {
            for index in [0, 1, 2, 32_767, 32_768, 46_367, 65_535] {
                let key = QuietKey::new(history, delta, index);
                assert_eq!(key.index(), index);
                rows.push((key, (Reverse(history), Reverse(delta), index)));
            }
        }
    }
    for (a, x) in &rows {
        for (b, y) in &rows {
            assert_eq!(a.cmp(b), x.cmp(y), "{x:?}, {y:?}");
        }
    }
}
