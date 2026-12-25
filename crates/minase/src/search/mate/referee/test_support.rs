use super::MateReferee;

// Register a synthetic collision with the diagram; the caller supplies a
// key that its test move will reach at a different position.
pub(in crate::search::mate) fn occupy_key(referee: &mut MateReferee, key: u64) {
    assert!(referee.seen.contains_ply(0));
    assert!(referee.seen.plies.insert(key, 0).is_none());
}
