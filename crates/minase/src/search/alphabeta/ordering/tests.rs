use super::{Move, MoveOrderKey, Reverse};

/// 捕獲手と整列キーのペアをMVV-LVA順で安定に整列する参照実装。
pub(in crate::search::alphabeta) fn order_captures(captures: &mut [(Move, MoveOrderKey)]) {
    captures.sort_by_key(|&(_, key)| (Reverse(key.captured_value), key.attacker_value));
}
