//! 成り権保留の新設、満了、恒久保留、および捕獲で消える状態を検査する。

use super::*;

/// promotion:zone-with-entry-delayは非移動駒を含む着手側の待機を高々1個だけ復元する。
/// chu-shogi.md第30条promotion:zone-with-entry-delayと[`candidates`](crate::predecessor::transient::candidates)のk+1通りの列挙により、新設と非移動駒の満了を検査する。
#[test]
fn article_30_zone_with_entry_delay_restores_expired_waiting_and_new_entry() {
    let rules = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        ..MoveRules::standard()
    };
    let from = sq(5, 7);
    let to = sq(5, 8);
    let a = sq(1, 9);
    let b = sq(2, 9);
    let base = position(
        Color::Black,
        &[
            (from, Color::Black, PieceKind::Pawn),
            (a, Color::Black, PieceKind::SilverGeneral),
            (b, Color::Black, PieceKind::SilverGeneral),
        ],
    );
    let mut q = base.clone();
    q.try_make_move(mv(from, to, false), &MoveGenerator::new(rules))
        .unwrap();
    assert!(q.promotion_deferred().contains(to));
    let result = checked(rules, &q);
    for deferred in [vec![], vec![a], vec![b]] {
        assert!(result.contains(&with_state(&base, &deferred, None)));
    }
}

/// promotion:zone-with-entry-delayの移動駒自身にあった待機も復元する。
#[test]
fn article_30_zone_with_entry_delay_restores_waiting_on_moving_piece() {
    // 第30条promotion:zone-with-entry-delay: 敵陣内の不成移動は新たな待機を生まず、既存の待機を満了させる。
    let rules = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        ..MoveRules::standard()
    };
    let from = sq(5, 9);
    let base = position(
        Color::Black,
        &[(from, Color::Black, PieceKind::SilverGeneral)],
    );
    let p = with_state(&base, &[from], None);
    let result = round_trip(rules, &p, mv(from, sq(5, 10), false));
    assert!(result.contains(&base));
}

/// promotion:zone-with-entry-delayとdeferred-pawn-last-rank-onlyの併用では複数の歩兵保留と1個の待機を同時に復元する。
#[test]
fn article_30_zone_with_entry_delay_deferred_pawn_last_rank_only_preserves_pawns_and_restores_one_waiting_piece()
 {
    // 第30条promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: 歩兵の恒久保留は全体の待機満了から除外する。
    let rules = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        deferred_pawn_last_rank_only: true,
        ..MoveRules::standard()
    };
    let from = sq(5, 8);
    let pawn = sq(1, 8);
    let waiting = sq(2, 9);
    let base = position(
        Color::Black,
        &[
            (from, Color::Black, PieceKind::Pawn),
            (pawn, Color::Black, PieceKind::Pawn),
            (waiting, Color::Black, PieceKind::SilverGeneral),
        ],
    );
    let p = with_state(&base, &[from, pawn, waiting], None);
    let result = round_trip(rules, &p, mv(from, sq(5, 9), false));
    assert!(result.contains(&with_state(&base, &[from, pawn], None)));
}

/// deferred-pawn-last-rank-onlyの保留歩兵が最奥段で成った直前局面をpromotion:standardとpromotion:zone-with-entry-delayの双方で復元できる。
#[test]
fn article_30_deferred_pawn_last_rank_only_deferred_pawn_promotion_at_last_rank_has_its_predecessor()
 {
    // 第30条deferred-pawn-last-rank-only: promotion:standardでは捕獲を伴う成り、promotion:zone-with-entry-delayでは非捕獲の成りから復元する。
    for promotion in [PromotionRule::Standard, PromotionRule::ZoneWithEntryDelay] {
        let rules = MoveRules {
            promotion,
            deferred_pawn_last_rank_only: true,
            ..MoveRules::standard()
        };
        let from = sq(5, 10);
        let to = sq(5, 11);
        let mut pieces = vec![(from, piece(Color::Black, PieceKind::Pawn))];
        if promotion == PromotionRule::Standard {
            pieces.push((to, piece(Color::White, PieceKind::SilverGeneral)));
        }
        let p = deferred_position(Color::Black, &pieces, &[from]);
        round_trip(rules, &p, mv(from, to, true));
    }
}

/// promotion:zone-with-entry-delayで2枚を捕獲した直前局面として、どちらか1枚が待機していた局面を復元できる。
/// [`predecessor`](crate::predecessor)の集合Aのpromotion:zone-with-entry-delay条件に従い、経由升と到達升のどちらか1駒に待機を復元する。
#[test]
fn article_30_zone_with_entry_delay_restores_waiting_on_either_of_two_captured_pieces() {
    let rules = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        ..MoveRules::standard()
    };
    let from = sq(5, 3);
    let mid = sq(5, 2);
    let to = sq(6, 2);
    let base = stocked_position(
        Color::Black,
        &[
            (from, piece(Color::Black, PieceKind::Lion)),
            (sq(11, 6), piece(Color::Black, PieceKind::Kirin)),
            (mid, piece(Color::White, PieceKind::SilverGeneral)),
            (to, piece(Color::White, PieceKind::SilverGeneral)),
        ],
    );
    let capture = Move {
        from,
        mid: Some(mid),
        to,
        promote: false,
    };
    let result = round_trip(rules, &base, capture);
    for deferred in [vec![mid], vec![to]] {
        assert!(result.contains(&with_state(&base, &deferred, None)));
    }
}
