//! 第17〜19条（成り）と第30条（成りに関するローカルルールP系）のテスト。
//!
//! [`msq`]の座標では先手（Black）の敵陣は段1〜4、相手側の最奥段は段1である（第3条6号）。

use super::{MoveGenerator, generated, generated_with, moves_from, msq, mv};
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::promotion::PromotionChoice::{NoPromotion, PromotionForced, PromotionOptional};
use crate::rules::{MoveRules, PromotionRule};

fn promotion_rules(rule: PromotionRule) -> MoveRules {
    MoveRules {
        promotion: rule,
        ..MoveRules::standard()
    }
}

fn modifier_rules(
    lance_last_rank_rescue: bool,
    go_between_last_rank_rescue: bool,
    deferred_pawn_last_rank_only: bool,
    forced_last_rank_promotion: bool,
) -> MoveRules {
    MoveRules {
        lance_last_rank_rescue,
        go_between_last_rank_rescue,
        deferred_pawn_last_rank_only,
        forced_last_rank_promotion,
        ..MoveRules::standard()
    }
}
use crate::board::Square;
use crate::test_util::{position, position_from_codes};

/// (from, to) が一致する着手を成り選択別に数える。
fn promotion_choices(moves: &[Move], from: Square, to: Square) -> (usize, usize) {
    let unpromoted = moves
        .iter()
        .filter(|m| m.from == from && m.to == to && m.mid.is_none() && !m.promote)
        .count();
    let promoted = moves
        .iter()
        .filter(|m| m.from == from && m.to == to && m.mid.is_none() && m.promote)
        .count();
    (unpromoted, promoted)
}

/// 成り・不成の2手がちょうど1手ずつ含まれることを検査する（第18条5項）。
fn assert_both_choices(moves: &[Move], from: Square, to: Square) {
    assert_eq!(promotion_choices(moves, from, to), (1, 1));
}

/// 不成の1手だけが含まれることを検査する。
fn assert_no_promotion(moves: &[Move], from: Square, to: Square) {
    assert_eq!(promotion_choices(moves, from, to), (1, 0));
}

// ---------------------------------------------------------------------------
// 第17条　成ることができる駒
// ---------------------------------------------------------------------------

// 王将・玉将・獅子・奔王は成らない（第17条1項）。
#[test]
fn article_17_1_king_lion_and_free_king_never_promote() {
    for kind in [PieceKind::King, PieceKind::Lion, PieceKind::FreeKing] {
        // 敵陣直前から入陣する着手を含めて、成り選択ありの変種が存在しない。
        let board = position(Color::Black, &[(msq(6, 5), Color::Black, kind)]);
        let moves = moves_from(&generated(&board), msq(6, 5));
        assert!(
            moves.iter().any(|m| m.to.rank() >= 8),
            "kind={kind:?} should enter the zone"
        );
        assert!(moves.iter().all(|m| !m.promote), "kind={kind:?}");
    }
}

// 再成の禁止（第17条4項）と敵陣内の捕獲による成り（第18条2項a・5項）。
#[test]
fn articles_17_4_and_18_2a_in_zone_capture_offers_promotion_only_to_unpromoted_pieces() {
    // 仲人の成駒の醉象は、敵陣内の捕獲でも太子へ成れない。
    let promoted_elephant = position_from_codes(
        Color::Black,
        &[
            (
                msq(6, 3),
                PieceCode::new_promoted(Color::Black, PieceKind::DrunkElephant).unwrap(),
            ),
            (
                msq(6, 2),
                PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
            ),
        ],
    );
    let moves = generated(&promoted_elephant);
    assert_no_promotion(&moves, msq(6, 3), msq(6, 2));

    // 対照: 初期駒の醉象と猛豹には、同じ捕獲で成りと不成がある。
    let from = msq(6, 3);
    let to = msq(6, 2);
    for kind in [PieceKind::DrunkElephant, PieceKind::FerociousLeopard] {
        let board = position(
            Color::Black,
            &[
                (from, Color::Black, kind),
                (to, Color::White, PieceKind::Pawn),
            ],
        );
        assert_eq!(
            promotion_choices(&generated(&board), from, to),
            (1, 1),
            "{kind:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 第18条　成ることができる着手
// ---------------------------------------------------------------------------

// 敵陣入りの成り（第18条1項・5項）。
#[test]
fn article_9_and_18_1_generation_and_application_promote_an_entering_silver() {
    let mut board = position(
        Color::Black,
        &[(msq(7, 5), Color::Black, PieceKind::SilverGeneral)],
    );
    let moves = generated(&board);
    // 直進して敵陣へ入る着手には成り・不成の2手がある。
    assert_both_choices(&moves, msq(7, 5), msq(7, 4));
    // 敵陣外から敵陣外への後斜め移動には成り変種がない。
    assert_no_promotion(&moves, msq(7, 5), msq(6, 6));
    let entry = mv(msq(7, 5), None, msq(7, 4), true);
    assert!(moves.contains(&entry));
    board.make_move_unchecked(entry, MoveRules::standard());
    assert_eq!(
        board.piece_at(entry.to),
        PieceCode::new_promoted(Color::Black, PieceKind::VerticalMover)
    );
}

// 第18条2項a・b、3項、4項: 捕獲では敵陣内と敵陣からの退出が対象になる。
#[test]
fn article_18_capture_promotion_depends_on_both_endpoints() {
    let rules = MoveRules::standard();
    for (from, to, capture, expected) in [
        (msq(6, 3), msq(6, 2), true, PromotionOptional),
        (msq(6, 3), msq(6, 2), false, NoPromotion),
        (msq(6, 4), msq(7, 5), true, PromotionOptional),
        (msq(6, 4), msq(7, 5), false, NoPromotion),
        (msq(6, 5), msq(6, 6), true, NoPromotion),
    ] {
        assert_eq!(
            rules.promotion_choice_for(
                Color::Black,
                PieceKind::FerociousLeopard,
                false,
                from,
                to,
                capture,
                false,
            ),
            expected,
            "{from:?} -> {to:?}, capture={capture}"
        );
    }
}

// 敵陣外へ出た後の再入による成り（第18条2項c・1項）。
#[test]
fn article_18_2c_reentry_offers_promotion_again() {
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::SilverGeneral),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    let rules = MoveRules::standard();
    // 敵陣入りで不成を選ぶ。
    assert_both_choices(&generated(&board), msq(6, 5), msq(6, 4));
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
    // 敵陣から非捕獲で退出する（後斜め）。
    assert_no_promotion(&generated(&board), msq(6, 4), msq(7, 5));
    board.make_move_unchecked(mv(msq(6, 4), None, msq(7, 5), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);
    // 改めて敵陣へ入る着手には成り・不成の2手が含まれる。
    assert_both_choices(&generated(&board), msq(7, 5), msq(6, 4));
}

// ---------------------------------------------------------------------------
// 第19条　最奥段における成り
// ---------------------------------------------------------------------------

// 歩兵の最奥段救済（第19条1項）。
#[test]
fn article_19_1_pawn_reaching_last_rank_may_promote() {
    let board = position(Color::Black, &[(msq(6, 2), Color::Black, PieceKind::Pawn)]);
    let moves = generated(&board);
    // 非捕獲の最奥段到達でも成り（金将と同じ動きの成駒）と不成の2手がある。
    assert_both_choices(&moves, msq(6, 2), msq(6, 1));
    let mut after = board.clone();
    after.make_move_unchecked(mv(msq(6, 2), None, msq(6, 1), true), MoveRules::standard());
    assert_eq!(
        after.piece_at(msq(6, 1)),
        PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral)
    );
}

// 最奥段で不成の歩兵は移動不能（第19条2項）。
#[test]
fn article_19_2_unpromoted_pawn_on_last_rank_is_immobile() {
    // 不成を選択した直後の局面を作る。
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 2), Color::Black, PieceKind::Pawn),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    let rules = MoveRules::standard();
    board.make_move_unchecked(mv(msq(6, 2), None, msq(6, 1), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
    // 第19条5項: 移動不能になっても駒は盤上に残る。
    assert_eq!(
        board.piece_at(msq(6, 1)),
        PieceCode::new(Color::Black, PieceKind::Pawn)
    );
    // 以後、最奥段の未成歩兵を from とする着手は生成されない。
    assert!(moves_from(&generated(&board), msq(6, 1)).is_empty());
}

// 標準規則では香車の最奥段救済はない（第19条4項）。
#[test]
fn article_19_and_30_lance_last_rank_rescue_lance_last_rank_promotion_depends_on_lance_last_rank_rescue()
 {
    let standard = MoveRules::standard();
    let lance_last_rank_rescue = MoveRules {
        lance_last_rank_rescue: true,
        ..standard
    };
    for (rules, from, to, capture, expected) in [
        (standard, msq(6, 3), msq(6, 1), false, NoPromotion),
        (standard, msq(6, 5), msq(6, 1), false, PromotionOptional),
        (standard, msq(6, 3), msq(6, 1), true, PromotionOptional),
        (
            lance_last_rank_rescue,
            msq(6, 3),
            msq(6, 1),
            false,
            PromotionOptional,
        ),
        (
            lance_last_rank_rescue,
            msq(6, 3),
            msq(6, 2),
            false,
            NoPromotion,
        ),
    ] {
        assert_eq!(
            rules.promotion_choice_for(
                Color::Black,
                PieceKind::Lance,
                false,
                from,
                to,
                capture,
                false
            ),
            expected,
            "{rules:?}: {from:?} -> {to:?}, capture={capture}"
        );
    }
}

/// chu-shogi.md第19条第1項、第18条第1項、第2項、および第30条lance-last-rank-rescueを検査する。
/// 成りの機会が重なっても、[`Move`]の正準形では同じ物理的行動は1つの値になる。
#[test]
fn article_19_18_overlapping_promotion_chances_yield_two_moves() {
    // 例1: 歩兵の最奥段捕獲（第18条2項aと第19条1項が重なる）でも2手だけ。
    let pawn = position(
        Color::Black,
        &[
            (msq(6, 2), Color::Black, PieceKind::Pawn),
            (msq(6, 1), Color::White, PieceKind::CopperGeneral),
        ],
    );
    assert_both_choices(&generated(&pawn), msq(6, 2), msq(6, 1));

    // 例2: lance-last-rank-rescue採用下で香車が敵陣外から最奥段へ走り込む（第18条1項とlance-last-rank-rescueが重なる）。
    let generator = MoveGenerator::new(modifier_rules(true, false, false, false));
    let lance = position(Color::Black, &[(msq(6, 5), Color::Black, PieceKind::Lance)]);
    assert_both_choices(&generated_with(&generator, &lance), msq(6, 5), msq(6, 1));
}

// ---------------------------------------------------------------------------
// 第30条　成りに関するローカルルール
// ---------------------------------------------------------------------------

// promotion:one-move-recovery（Hodges式成り権回復）。不成後は敵陣内で1回待機し、次の敵陣内
// 非捕獲移動で成れる。再不成でトグルする。
#[test]
fn article_30_one_move_recovery_promotion_right_recovers_after_one_wait_and_toggles() {
    let rules = promotion_rules(PromotionRule::OneMoveRecovery);
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::FerociousLeopard),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );

    // 敵陣入り。成り・不成を選べる（第18条1項）ので不成を選ぶ。
    assert_both_choices(&generated_with(&generator, &board), msq(6, 5), msq(6, 4));
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);

    // 不成直後の敵陣内非捕獲移動は待機に当たり、成り変種がない。
    assert_no_promotion(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
    board.make_move_unchecked(mv(msq(6, 4), None, msq(6, 3), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);

    // 待機後の敵陣内非捕獲移動では成り権が回復する。再び不成を選ぶ。
    assert_both_choices(&generated_with(&generator, &board), msq(6, 3), msq(6, 2));
    board.make_move_unchecked(mv(msq(6, 3), None, msq(6, 2), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);

    // 回復後の再不成で本規則を改めて適用し、次の1回は待機になる。
    assert_no_promotion(&generated_with(&generator, &board), msq(6, 2), msq(6, 1));
    board.make_move_unchecked(mv(msq(6, 2), None, msq(6, 1), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);

    // その次の敵陣内非捕獲移動（後斜め (5,2)）で再び成れる。
    assert_both_choices(&generated_with(&generator, &board), msq(6, 1), msq(5, 2));
}

// promotion:one-move-recoveryの補充規定: 回復した成り権も、到達升が敵陣にある非捕獲着手でだけ使える。
// 金将は入陣で不成を選び、敵陣内の横移動で待機してから、敵陣内と敵陣外の両方へ動ける。
#[test]
fn article_30_one_move_recovery_recovered_promotion_requires_a_quiet_move_ending_in_the_zone() {
    let rules = promotion_rules(PromotionRule::OneMoveRecovery);
    let generator = MoveGenerator::new(rules);

    // 敵陣と関わらない非捕獲着手には、promotion:one-move-recoveryでも成りの選択肢がない（第18条1項）。
    let outside = position(
        Color::Black,
        &[(msq(6, 8), Color::Black, PieceKind::GoldGeneral)],
    );
    assert_no_promotion(&generated_with(&generator, &outside), msq(6, 8), msq(6, 7));

    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::GoldGeneral),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
    assert_no_promotion(&generated_with(&generator, &board), msq(6, 4), msq(5, 4));
    board.make_move_unchecked(mv(msq(6, 4), None, msq(5, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);

    let moves = generated_with(&generator, &board);
    // 待機を終えたので、敵陣内の非捕獲着手では成れる。
    assert_both_choices(&moves, msq(5, 4), msq(4, 4));
    // 敵陣から出る非捕獲着手では成れない。
    assert_no_promotion(&moves, msq(5, 4), msq(5, 5));
}

// 第30条promotion:zone-with-entry-delay: 捕獲の有無によらず、入陣で不成を選ぶと直後の自手番だけ待機する。
#[test]
fn article_30_zone_with_entry_delay_entry_defers_quiet_promotion_until_the_following_own_turn() {
    let rules = promotion_rules(PromotionRule::ZoneWithEntryDelay);
    let generator = MoveGenerator::new(rules);
    for (article, extra) in [
        ("第30条promotion:zone-with-entry-delay: 非捕獲の入陣", None),
        (
            "第30条promotion:zone-with-entry-delay: 捕獲の入陣",
            Some((msq(6, 4), Color::White, PieceKind::Pawn)),
        ),
    ] {
        let mut pieces = vec![
            (msq(6, 5), Color::Black, PieceKind::FerociousLeopard),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ];
        pieces.extend(extra);
        let mut board = position(Color::Black, &pieces);
        assert_eq!(
            promotion_choices(&generated_with(&generator, &board), msq(6, 5), msq(6, 4)),
            (1, 1),
            "{article}: 6e→6d"
        );
        board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
        board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
        assert_eq!(
            promotion_choices(&generated_with(&generator, &board), msq(6, 4), msq(6, 3)),
            (1, 0),
            "{article}: 待機中の6d→6c"
        );
        board.make_move_unchecked(mv(msq(6, 4), None, msq(6, 3), false), rules);
        board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);
        assert_eq!(
            promotion_choices(&generated_with(&generator, &board), msq(6, 3), msq(6, 2)),
            (1, 1),
            "{article}: 待機満了後の6c→6b"
        );
    }
}

#[test]
fn article_30_zone_with_entry_delay_waiting_does_not_block_a_capture_promotion() {
    // 第30条promotion:zone-with-entry-delay: 待機中でも、敵陣内の捕獲による成りの機会は妨げない。
    let rules = promotion_rules(PromotionRule::ZoneWithEntryDelay);
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::FerociousLeopard),
            (msq(6, 3), Color::White, PieceKind::Pawn),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);

    assert_both_choices(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
}

#[test]
fn article_30_zone_with_entry_delay_quiet_move_started_in_zone_does_not_create_waiting() {
    // 第30条promotion:zone-with-entry-delay: 敵陣内で開始する非捕獲着手の不成は、新たな待機を生じさせない。
    let rules = promotion_rules(PromotionRule::ZoneWithEntryDelay);
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 4), Color::Black, PieceKind::FerociousLeopard),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    assert_both_choices(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
    board.make_move_unchecked(mv(msq(6, 4), None, msq(6, 3), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);

    assert_both_choices(&generated_with(&generator, &board), msq(6, 3), msq(6, 2));
}

#[test]
fn article_30_zone_with_entry_delay_quiet_exit_from_zone_offers_promotion() {
    // 第30条promotion:zone-with-entry-delay: 敵陣から出る非捕獲着手にも成りの選択肢がある。
    let rules = promotion_rules(PromotionRule::ZoneWithEntryDelay);
    let generator = MoveGenerator::new(rules);
    let board = position(
        Color::Black,
        &[(msq(6, 4), Color::Black, PieceKind::FerociousLeopard)],
    );

    assert_both_choices(&generated_with(&generator, &board), msq(6, 4), msq(6, 5));
}

#[test]
fn article_30_zone_with_entry_delay_waiting_expires_when_another_piece_moves() {
    // 第30条promotion:zone-with-entry-delay: 待機は当該駒ではなく、その側が何かを動かした直後に満了する。
    let rules = promotion_rules(PromotionRule::ZoneWithEntryDelay);
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::FerociousLeopard),
            (msq(2, 8), Color::Black, PieceKind::GoldGeneral),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
    board.make_move_unchecked(mv(msq(2, 8), None, msq(2, 7), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);

    assert_both_choices(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
}

// go-between-last-rank-rescue（仲人の最奥段救済）はlance-last-rank-rescue（香車の最奥段救済）と独立している。
#[test]
fn article_30_go_between_last_rank_rescue_go_between_last_rank_promotion_depends_on_go_between_last_rank_rescue()
 {
    for (rules, expected) in [
        (MoveRules::standard(), NoPromotion),
        (modifier_rules(true, false, false, false), NoPromotion),
        (modifier_rules(false, true, false, false), PromotionOptional),
    ] {
        assert_eq!(
            rules.promotion_choice_for(
                Color::Black,
                PieceKind::GoBetween,
                false,
                msq(6, 2),
                msq(6, 1),
                false,
                false,
            ),
            expected,
            "{rules:?}"
        );
    }
}

// 第19条2・3項の移動不能は歩兵と香車に限る。
#[test]
fn articles_19_and_30_go_between_last_rank_rescue_unpromoted_go_between_can_leave_the_last_rank() {
    let generator = MoveGenerator::new(modifier_rules(false, true, false, false));
    let unpromoted = position(
        Color::Black,
        &[(msq(6, 1), Color::Black, PieceKind::GoBetween)],
    );
    assert_eq!(
        generated_with(&generator, &unpromoted),
        [mv(msq(6, 1), None, msq(6, 2), false)]
    );
}

#[test]
fn article_30_deferred_pawn_last_rank_only_deferred_pawn_cannot_promote_on_a_later_capture() {
    // 第30条deferred-pawn-last-rank-only: 敵陣入りで不成を選んだ歩兵は、以後の敵陣内捕獲でも成れない。
    let rules = modifier_rules(false, false, true, false);
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::Pawn),
            (msq(6, 3), Color::White, PieceKind::Pawn),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);

    assert_no_promotion(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
}

#[test]
fn article_30_deferred_pawn_last_rank_only_deferred_pawn_last_rank_promotion_depends_on_the_adopted_rule()
 {
    let cases = [
        (
            "第30条deferred-pawn-last-rank-only: 標準規則の非捕獲では成れない",
            modifier_rules(false, false, true, false),
            None,
            (1, 0),
        ),
        (
            "第30条promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: 非捕獲でも強制成り",
            MoveRules {
                promotion: PromotionRule::ZoneWithEntryDelay,
                deferred_pawn_last_rank_only: true,
                ..MoveRules::standard()
            },
            None,
            (0, 1),
        ),
        (
            "第30条deferred-pawn-last-rank-only: 捕獲では強制成り",
            modifier_rules(false, false, true, false),
            Some((msq(6, 1), Color::White, PieceKind::Lance)),
            (0, 1),
        ),
    ];
    for (article, rules, extra, expected) in cases {
        let mut pieces = vec![
            (msq(6, 5), Color::Black, PieceKind::Pawn),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ];
        pieces.extend(extra);
        let mut board = position(Color::Black, &pieces);
        for (from, to) in [
            (msq(6, 5), msq(6, 4)),
            (msq(1, 7), msq(1, 8)),
            (msq(6, 4), msq(6, 3)),
            (msq(1, 8), msq(1, 7)),
            (msq(6, 3), msq(6, 2)),
            (msq(1, 7), msq(1, 8)),
        ] {
            board.make_move_unchecked(mv(from, None, to, false), rules);
        }
        let moves = generated_with(&MoveGenerator::new(rules), &board);
        assert_eq!(
            promotion_choices(&moves, msq(6, 2), msq(6, 1)),
            expected,
            "{article}: rules={rules:?}, extra={extra:?}, 6b→6a"
        );
    }
}

#[test]
fn article_30_deferred_pawn_last_rank_only_unmarked_pawn_has_no_quiet_last_rank_relief() {
    // 第30条deferred-pawn-last-rank-only: 保留状態でない歩兵には第19条1項の最奥段救済を適用しない。
    let from = msq(6, 2);
    let to = msq(6, 1);
    let standard = MoveRules::standard();
    let deferred_pawn_last_rank_only = MoveRules {
        deferred_pawn_last_rank_only: true,
        ..standard
    };
    for (rules, expected) in [
        (standard, PromotionOptional),
        (deferred_pawn_last_rank_only, NoPromotion),
    ] {
        assert_eq!(
            rules.promotion_choice_for(
                Color::Black,
                PieceKind::Pawn,
                false,
                from,
                to,
                false,
                false
            ),
            expected,
            "{rules:?}"
        );
    }
}

#[test]
fn article_30_zone_with_entry_delay_deferred_pawn_last_rank_only_deferred_pawn_stays_unpromotable_after_waiting_expires()
 {
    // 第30条promotion:zone-with-entry-delay・deferred-pawn-last-rank-only: promotion:zone-with-entry-delayの待機が別駒の着手で満了しても、deferred-pawn-last-rank-onlyの歩兵保留は恒久に残る。
    let rules = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        deferred_pawn_last_rank_only: true,
        ..MoveRules::standard()
    };
    let generator = MoveGenerator::new(rules);
    let mut board = position(
        Color::Black,
        &[
            (msq(6, 5), Color::Black, PieceKind::Pawn),
            (msq(2, 8), Color::Black, PieceKind::GoldGeneral),
            (msq(1, 7), Color::White, PieceKind::GoBetween),
        ],
    );
    board.make_move_unchecked(mv(msq(6, 5), None, msq(6, 4), false), rules);
    board.make_move_unchecked(mv(msq(1, 7), None, msq(1, 8), false), rules);
    board.make_move_unchecked(mv(msq(2, 8), None, msq(2, 7), false), rules);
    board.make_move_unchecked(mv(msq(1, 8), None, msq(1, 7), false), rules);

    assert_no_promotion(&generated_with(&generator, &board), msq(6, 4), msq(6, 3));
}

#[test]
fn article_30_forced_last_rank_promotion_forces_promotion_only_for_forward_only_pieces_on_the_last_rank()
 {
    let forced_last_rank_promotion = modifier_rules(false, false, false, true);
    let zone_with_entry_delay_forced_last_rank_promotion = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        ..forced_last_rank_promotion
    };
    for (rules, kind, from, to, capture, expected) in [
        (
            forced_last_rank_promotion,
            PieceKind::Lance,
            msq(6, 5),
            msq(6, 1),
            false,
            PromotionForced,
        ),
        (
            forced_last_rank_promotion,
            PieceKind::Lance,
            msq(6, 5),
            msq(6, 4),
            false,
            PromotionOptional,
        ),
        (
            forced_last_rank_promotion,
            PieceKind::Pawn,
            msq(6, 2),
            msq(6, 1),
            false,
            PromotionForced,
        ),
        (
            forced_last_rank_promotion,
            PieceKind::Lance,
            msq(6, 3),
            msq(6, 1),
            false,
            NoPromotion,
        ),
        (
            zone_with_entry_delay_forced_last_rank_promotion,
            PieceKind::Lance,
            msq(6, 3),
            msq(6, 1),
            false,
            PromotionForced,
        ),
        (
            forced_last_rank_promotion,
            PieceKind::SilverGeneral,
            msq(6, 2),
            msq(5, 1),
            true,
            PromotionOptional,
        ),
    ] {
        assert_eq!(
            rules.promotion_choice_for(Color::Black, kind, false, from, to, capture, false),
            expected,
            "{rules:?}: {kind:?} {from:?} -> {to:?}"
        );
    }
}

#[test]
fn article_30_forced_last_rank_promotion_generation_and_application_require_promotion() {
    let rules = modifier_rules(false, false, false, true);
    let from = msq(6, 5);
    let to = msq(6, 1);
    let mut board = position(Color::Black, &[(from, Color::Black, PieceKind::Lance)]);
    let moves = generated_with(&MoveGenerator::new(rules), &board);
    assert_eq!(promotion_choices(&moves, from, to), (0, 1));
    let promoted = moves
        .into_iter()
        .find(|mv| mv.from == from && mv.to == to)
        .unwrap();
    board.make_move_unchecked(promoted, rules);
    assert_eq!(
        board.piece_at(to),
        PieceCode::new_promoted(Color::Black, PieceKind::WhiteHorse)
    );
}
