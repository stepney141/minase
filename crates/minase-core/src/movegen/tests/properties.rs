//! 横断性質のテスト。
//!
//! 先後の180度回転対称、着手の正準形、および着手の適用と復元を検査する。
//! 正準形は[`Move`]の経由升捕獲の不変条件と、[`MoveGenerator::generate_moves`]の
//! 自駒への到達と重複に関する契約に基づく。
//! 往復は[`Position`]の全フィールドと両Zobrist値が戻る契約に基づき、
//! シードを固定した決定的プレイアウトで検査する。

use std::collections::{BTreeSet, HashSet};
use std::num::{NonZeroU64, NonZeroUsize};

use super::{
    MoveGenerator, PROMOTION_PAIRS, TWO_STAGE_KINDS, forward_rank_delta, generated_captures_with,
    generated_with, msq, same_board,
};
use crate::board::Square;
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::{Position, PositionBuilder};
use crate::rng::XorShift64;
use crate::rules::{LionRule, MoveRules, PromotionRule, Rules};

/// 盤の180度回転写像（第5条の盤は12×12）。
fn rotate_square(square: Square) -> Square {
    Square::new(11 - square.file(), 11 - square.rank()).unwrap()
}

/// 着手全体への180度回転写像。
fn rotate_move(mv: Move) -> Move {
    Move {
        from: rotate_square(mv.from),
        mid: mv.mid.map(rotate_square),
        to: rotate_square(mv.to),
        promote: mv.promote,
    }
}

/// 単駒の局面を作る。
fn single_piece(side_to_move: Color, square: Square, code: PieceCode) -> Position {
    let mut builder = PositionBuilder::new(side_to_move);
    builder.put(square, code).unwrap();
    builder.finish().unwrap()
}

// 後手駒の到達升集合は、先手駒を180度回転した升に置いた集合の回転像と
// 一致する（第9条、第3条3号）。成駒にも適用される。
#[test]
fn article_9_black_and_white_move_sets_are_180_degree_symmetric() {
    let promoted_only = [
        PieceKind::WhiteHorse,
        PieceKind::Whale,
        PieceKind::FlyingStag,
        PieceKind::FreeBoar,
        PieceKind::FlyingOx,
        PieceKind::CrownPrince,
        PieceKind::HornedFalcon,
        PieceKind::SoaringEagle,
    ];
    let generator = MoveGenerator::standard();
    for kind in PieceKind::ALL {
        // 未成コード（初期駒21種）と成駒コード（成り先18種）の両方を検査する。
        let mut codes: Vec<(PieceCode, PieceCode)> = Vec::new();
        if !promoted_only.contains(&kind) {
            codes.push((
                PieceCode::new(Color::White, kind)
                    .expect("generated fixture uses an unpromoted-capable kind"),
                PieceCode::new(Color::Black, kind)
                    .expect("generated fixture uses an unpromoted-capable kind"),
            ));
        }
        if let (Some(white), Some(black)) = (
            PieceCode::new_promoted(Color::White, kind),
            PieceCode::new_promoted(Color::Black, kind),
        ) {
            codes.push((white, black));
        }

        for (white_code, black_code) in codes {
            for square in Square::all() {
                let white_moves: HashSet<Move> =
                    generated_with(&generator, &single_piece(Color::White, square, white_code))
                        .into_iter()
                        .collect();
                let black_moves: HashSet<Move> = generated_with(
                    &generator,
                    &single_piece(Color::Black, rotate_square(square), black_code),
                )
                .into_iter()
                .collect();
                let rotated: HashSet<Move> = white_moves.into_iter().map(rotate_move).collect();
                assert_eq!(
                    rotated,
                    black_moves,
                    "kind={kind:?}, square={square:?}, promoted={}",
                    white_code.is_promoted()
                );
            }
        }
    }
}

/// 着手が捕獲する升の期待集合（mid と、相手駒がいる到達升。第7条3項・第12条4項）。
fn expected_captures(position: &Position, mv: Move) -> BTreeSet<Square> {
    let enemy = position.pieces_of(position.side_to_move().opposite());
    let mut captures = BTreeSet::new();
    if let Some(mid) = mv.mid {
        captures.insert(mid);
    }
    if mv.to != mv.from && enemy.contains(mv.to) {
        captures.insert(mv.to);
    }
    captures
}

/// 全手列から規則上の捕獲手だけを残した列と、捕獲専用生成の列が一致することを検査する。
fn assert_capture_generation_matches(generator: &MoveGenerator, position: &Position) {
    let expected: Vec<_> = generated_with(generator, position)
        .into_iter()
        .filter(|&mv| !expected_captures(position, mv).is_empty())
        .collect();
    let actual = generated_captures_with(generator, position);
    assert_eq!(actual, expected);
}

/// 指定駒だけを置いた局面と、残りの全升を相手駒で埋めた局面を作る。
fn capture_extreme_position(from: Square, code: PieceCode, dense: bool) -> Position {
    let mut builder = PositionBuilder::new(Color::Black);
    builder.put(from, code).unwrap();
    if dense {
        let enemy = PieceCode::new(Color::White, PieceKind::Pawn).unwrap();
        for square in Square::all().filter(|&square| square != from) {
            builder.put(square, enemy).unwrap();
        }
    }
    builder.finish().unwrap()
}

/// [`MoveGenerator::generate_captures`]の契約を全駒種と代表升で検査する。
/// 他が空升だけなら捕獲はなく、他の全升が相手駒なら全手列の捕獲部分列と一致する。
#[test]
fn capture_generation_matches_full_generation_for_every_kind_at_representative_squares() {
    let generator = MoveGenerator::standard();
    let promoted_only = [
        PieceKind::WhiteHorse,
        PieceKind::Whale,
        PieceKind::FlyingStag,
        PieceKind::FreeBoar,
        PieceKind::FlyingOx,
        PieceKind::CrownPrince,
        PieceKind::HornedFalcon,
        PieceKind::SoaringEagle,
    ];

    for kind in PieceKind::ALL {
        let mut codes = Vec::new();
        if !promoted_only.contains(&kind) {
            codes.push(PieceCode::new(Color::Black, kind).unwrap());
        }
        if let Some(promoted) = PieceCode::new_promoted(Color::Black, kind) {
            codes.push(promoted);
        }

        for code in codes {
            // 四隅、中央、入陣の直前・直後、最奥段の直前を含む。
            for from in [
                msq(1, 1),
                msq(12, 1),
                msq(1, 12),
                msq(12, 12),
                msq(6, 6),
                msq(6, 5),
                msq(6, 4),
                msq(6, 2),
                msq(6, 1),
            ] {
                let sparse = capture_extreme_position(from, code, false);
                assert!(
                    generated_captures_with(&generator, &sparse).is_empty(),
                    "kind={kind:?}, from={from:?}, promoted={}",
                    code.is_promoted()
                );

                let dense = capture_extreme_position(from, code, true);
                assert_capture_generation_matches(&generator, &dense);
            }
        }
    }
}

/// [`MoveGenerator::generate_captures`]の契約に従い、経由升捕獲、到達升捕獲、
/// 2枚取り、居喰い、および捕獲を伴う成りも、全手列の捕獲部分列と順序まで一致する。
#[test]
fn capture_generation_matches_full_generation_for_special_and_promoting_captures() {
    let mut builder = PositionBuilder::new(Color::Black);
    let black = |kind| PieceCode::new(Color::Black, kind).unwrap();
    let promoted = |kind| PieceCode::new_promoted(Color::Black, kind).unwrap();
    let enemy = PieceCode::new(Color::White, PieceKind::Pawn).unwrap();

    builder.put(msq(6, 7), black(PieceKind::Lion)).unwrap();
    for square in [msq(6, 6), msq(6, 5), msq(7, 5)] {
        builder.put(square, enemy).unwrap();
    }

    builder
        .put(msq(3, 7), promoted(PieceKind::HornedFalcon))
        .unwrap();
    for square in [msq(3, 6), msq(3, 5)] {
        builder.put(square, enemy).unwrap();
    }

    builder
        .put(msq(10, 7), promoted(PieceKind::SoaringEagle))
        .unwrap();
    for square in [msq(9, 6), msq(8, 5), msq(12, 5)] {
        builder.put(square, enemy).unwrap();
    }

    builder
        .put(msq(1, 3), black(PieceKind::FerociousLeopard))
        .unwrap();
    builder.put(msq(1, 2), enemy).unwrap();

    let position = builder.finish().unwrap();
    let generator = MoveGenerator::standard();
    let expected: Vec<_> = generated_with(&generator, &position)
        .into_iter()
        .filter(|&mv| !expected_captures(&position, mv).is_empty())
        .collect();
    let sentinel = super::mv(msq(12, 12), None, msq(12, 12), false);
    let mut appended = vec![sentinel];
    generator.generate_captures(&position, &mut appended);
    assert_eq!(appended[0], sentinel);
    let captures = &appended[1..];
    assert_eq!(captures, expected);
    assert!(
        captures
            .iter()
            .any(|mv| mv.mid.is_some() && mv.to == mv.from)
    );
    assert!(
        captures
            .iter()
            .any(|mv| { expected_captures(&position, *mv).len() == 2 })
    );
    assert!(
        captures
            .iter()
            .any(|mv| mv.mid.is_none() && mv.to != mv.from)
    );
    assert!(captures.iter().any(|mv| mv.promote));
}

/// 正準形の不変条件と第6〜7条・第17〜18条の全域性質を1局面分検査する。
fn assert_canonical_invariants(position: &Position, moves: &[Move], ply: usize) {
    let side = position.side_to_move();
    let own = position.pieces_of(side);
    let enemy = position.pieces_of(side.opposite());
    let forward = forward_rank_delta(side);
    let move_set: HashSet<Move> = moves.iter().copied().collect();
    // (4) 同一の (from, mid, to, 成り選択) は高々1回。
    assert_eq!(move_set.len(), moves.len(), "duplicate move at ply {ply}");

    for &m in moves {
        let piece = position
            .piece_at(m.from)
            .unwrap_or_else(|| panic!("empty from at ply {ply}: {m:?}"));
        let kind = piece.kind().unwrap();
        // 手番側の駒だけが動く（第6条1項・2項、第26条1項の裏面）。
        assert_eq!(piece.color(), Some(side), "ply={ply}, move={m:?}");
        // 到達升は自駒升でない（第7条2項）。
        if m.to != m.from {
            assert!(!own.contains(m.to), "ply={ply}, move={m:?}");
        }
        // (3) to=from かつ mid なしはじっとで、駒は獅子・角鷹・飛鷲（第6条5項）。
        if m.to == m.from && m.mid.is_none() {
            assert!(TWO_STAGE_KINDS.contains(&kind), "ply={ply}, move={m:?}");
        }
        if let Some(mid) = m.mid {
            // (1) mid には適用前に相手駒がある。
            assert!(enemy.contains(mid), "ply={ply}, move={m:?}");
            // 同じ駒を2回取らない（第7条9項）。
            assert_ne!(mid, m.from, "ply={ply}, move={m:?}");
            assert_ne!(mid, m.to, "ply={ply}, move={m:?}");
            // mid あり ⇒ 成り選択なし（第18条6項・7項）。
            assert!(!m.promote, "ply={ply}, move={m:?}");
            // (2) mid を持てるのは獅子・角鷹・飛鷲だけで、mid は駒種ごとの
            // 第1段階の隣接升に限る（第11条1項・2項、第12条）。
            let df = i16::from(mid.file()) - i16::from(m.from.file());
            let dr = i16::from(mid.rank()) - i16::from(m.from.rank());
            match kind {
                PieceKind::Lion => {
                    assert_eq!(df.abs().max(dr.abs()), 1, "ply={ply}, move={m:?}");
                }
                PieceKind::HornedFalcon => {
                    assert_eq!((df, dr), (0, i16::from(forward)), "ply={ply}, move={m:?}");
                }
                PieceKind::SoaringEagle => {
                    assert_eq!(df.abs(), 1, "ply={ply}, move={m:?}");
                    assert_eq!(dr, i16::from(forward), "ply={ply}, move={m:?}");
                }
                other => panic!("mid on non two-stage kind {other:?}: ply={ply}, move={m:?}"),
            }
        }
        if m.promote {
            // 成り選択ありには不成の対がある（第18条5項）。
            assert!(
                move_set.contains(&Move {
                    promote: false,
                    ..m
                }),
                "ply={ply}, move={m:?}"
            );
            // 成れるのは未成の18種だけ（第17条1項・2項・4項）。
            assert!(!piece.is_promoted(), "ply={ply}, move={m:?}");
            assert!(
                PROMOTION_PAIRS.iter().any(|&(base, _)| base == kind),
                "ply={ply}, move={m:?}"
            );
        }
    }
}

/// 着手適用後の盤面変化が第6条2項・第7条3項・第9条（成り先18組）に従うことを検査する。
fn assert_application_effects(
    before: &Position,
    after: &Position,
    mv: Move,
    capture_count: usize,
    ply: usize,
) {
    let side = before.side_to_move();
    let enemy = before.pieces_of(side.opposite());

    // 手番は必ず相手へ移る（第6条1項、第12条11項）。
    assert_eq!(after.side_to_move(), side.opposite(), "ply={ply}");
    // 自駒数は不変、相手駒数は捕獲分だけ減る（第4条4項、第6条2項）。
    assert_eq!(
        before.pieces_of(side).popcount(),
        after.pieces_of(side).popcount(),
        "ply={ply}, move={mv:?}"
    );
    assert_eq!(
        before.pieces_of(side.opposite()).popcount(),
        after.pieces_of(side.opposite()).popcount() + capture_count as u32,
        "ply={ply}, move={mv:?}"
    );
    // 変化する升は from・to・捕獲升に限る。
    for square in Square::all() {
        if before.piece_at(square) != after.piece_at(square) {
            assert!(
                square == mv.from
                    || square == mv.to
                    || (mv.mid == Some(square) && enemy.contains(square)),
                "ply={ply}, move={mv:?}, square={square:?}"
            );
        }
    }
    // じっとなら盤面は不変（第6条4項）。
    if mv.to == mv.from && mv.mid.is_none() {
        assert!(same_board(before, after), "ply={ply}, move={mv:?}");
    }
    // 駒種の変化は成り対応18組の向きに限る（第17条3項）。
    let moved_before = before.piece_at(mv.from).unwrap();
    let moved_after = after.piece_at(mv.to).unwrap();
    if mv.promote {
        let promoted_kind = PROMOTION_PAIRS
            .iter()
            .find(|&&(base, _)| base == moved_before.kind().unwrap())
            .map(|&(_, promoted)| promoted)
            .unwrap();
        assert_eq!(
            Some(moved_after),
            PieceCode::new_promoted(side, promoted_kind),
            "ply={ply}, move={mv:?}"
        );
    } else {
        assert_eq!(moved_after, moved_before, "ply={ply}, move={mv:?}");
    }
}

/// シード固定プレイアウトで正準形不変条件と適用効果を検査する。
fn playout_canonical(rules: MoveRules, seed: u64, plies: usize) -> (usize, usize, usize) {
    let mut captures_seen = 0;
    let mut promotions_seen = 0;
    let mut double_moves_seen = 0;
    let generator = MoveGenerator::new(rules);
    let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
    let mut position = Position::initial();
    for ply in 0..plies {
        let moves = generated_with(&generator, &position);
        if moves.is_empty() {
            break;
        }
        assert_canonical_invariants(&position, &moves, ply);
        let mv = moves[rng.index(NonZeroUsize::new(moves.len()).unwrap())];
        let before = position.clone();
        let capture_count = expected_captures(&before, mv).len();
        captures_seen += capture_count;
        promotions_seen += usize::from(mv.promote);
        double_moves_seen += usize::from(mv.mid.is_some());
        position.make_move_unchecked(mv, rules);
        assert_application_effects(&before, &position, mv, capture_count, ply);
    }
    (captures_seen, promotions_seen, double_moves_seen)
}

/// [`Move`]の正準形と[`MoveGenerator::generate_moves`]の契約を検査する。
/// 併せてchu-shogi.md第6条、第7条、第17条、第18条の性質を到達可能局面で検査する。
#[test]
fn article_6_7_17_18_mc_canonical_move_invariants_hold_in_seeded_playouts() {
    let standard = playout_canonical(MoveRules::standard(), 0x5255_4c45_5345_5401, 96);
    let modified = playout_canonical(
        MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            lance_last_rank_rescue: true,
            go_between_last_rank_rescue: true,
            ..MoveRules::standard()
        },
        0x5255_4c45_5345_5402,
        96,
    );
    assert!(
        standard.0 + modified.0 > 0,
        "捕獲が出現しないシードは検査力が弱い"
    );
    assert!(
        standard.1 + modified.1 > 0,
        "成りが出現しないシードは検査力が弱い"
    );
    assert!(
        standard.2 + modified.2 > 0,
        "2段階移動が出現しないシードは検査力が弱い"
    );
}

/// シード固定プレイアウトの各局面で捕獲専用生成の同値性を検査する。
fn playout_capture_generation(rules: MoveRules, seed: u64, plies: usize) {
    let generator = MoveGenerator::new(rules);
    let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
    let mut position = Position::initial();
    for _ in 0..plies {
        let moves = generated_with(&generator, &position);
        let (expected_captures, expected_quiets): (Vec<_>, Vec<_>) = moves
            .iter()
            .copied()
            .partition(|&mv| !expected_captures(&position, mv).is_empty());
        assert_eq!(
            generated_captures_with(&generator, &position),
            expected_captures
        );
        let mut quiets = Vec::new();
        generator.generate_quiets(&position, &mut Vec::new(), &mut quiets);
        assert_eq!(quiets, expected_quiets);
        if moves.is_empty() {
            break;
        }
        position.make_move_unchecked(
            moves[rng.index(NonZeroUsize::new(moves.len()).unwrap())],
            rules,
        );
    }
}

/// [`MoveGenerator::generate_captures`]の部分列の契約を到達可能局面でも検査する。
#[test]
fn capture_generation_matches_full_generation_in_seeded_playouts() {
    let rule_sets = [
        MoveRules::standard(),
        Rules::LISHOGI.moves,
        MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            lance_last_rank_rescue: true,
            go_between_last_rank_rescue: true,
            ..MoveRules::standard()
        },
        MoveRules {
            promotion: PromotionRule::ZoneWithEntryDelay,
            deferred_pawn_last_rank_only: true,
            forced_last_rank_promotion: true,
            ..MoveRules::standard()
        },
        MoveRules {
            lion: LionRule::ProtectedNonLion,
            per_step_protection: true,
            ..MoveRules::standard()
        },
    ];
    for (index, rules) in rule_sets.into_iter().enumerate() {
        playout_capture_generation(rules, 0x4341_5054_5552_4501 + index as u64, 128);
    }
}

/// シード固定プレイアウトで全生成手の適用・復元の往復を検査する。
fn playout_round_trip(rules: MoveRules, seed: u64, plies: usize) {
    let generator = MoveGenerator::new(rules);
    let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
    let mut position = Position::initial();
    for ply in 0..plies {
        let moves = generated_with(&generator, &position);
        if moves.is_empty() {
            break;
        }
        let before = position.clone();
        for &mv in &moves {
            // 2枚取り・居喰い・じっと・成りを含む全種の着手で完全に復元される。
            let undo = position.make_move_unchecked(mv, rules);
            position.unmake_move(undo);
            assert_eq!(position, before, "ply={ply}, move={mv:?}");
        }
        position.make_move_unchecked(
            moves[rng.index(NonZeroUsize::new(moves.len()).unwrap())],
            rules,
        );
    }
}

/// [`Position::make_move_unchecked`]と[`Position::unmake_move`]の往復で
/// [`Position`]の全フィールドと両Zobrist値が戻ることを検査する。
#[test]
fn mc_make_unmake_round_trips_every_generated_move() {
    playout_round_trip(MoveRules::standard(), 0x5255_4c45_5345_5403, 64);
    // promotion:one-move-recoveryの成り権状態（第24条1項dに関わる一時的権利）も含めて復元されることを、
    // promotion:one-move-recovery採用プレイアウトで確認する。
    playout_round_trip(
        MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..MoveRules::standard()
        },
        0x5255_4c45_5345_5404,
        64,
    );
}

/// [`MoveGenerator::generate_quiets`]の順序の契約を、規則の標本ごとに検査する。
#[test]
fn quiet_generation_preserves_order_for_special_moves_and_all_rules() {
    for rules in crate::test_util::capture_test_rules() {
        let generator = MoveGenerator::new(rules);
        let mut base = Vec::new();
        let mut quiets = Vec::new();
        for kind in [
            PieceKind::Lion,
            PieceKind::HornedFalcon,
            PieceKind::SoaringEagle,
        ] {
            let code = if kind == PieceKind::Lion {
                PieceCode::new(Color::Black, kind).unwrap()
            } else {
                PieceCode::new_promoted(Color::Black, kind).unwrap()
            };
            let from = Square::new(5, 5).unwrap();
            let mid = Square::new(
                if kind == PieceKind::SoaringEagle {
                    4
                } else {
                    5
                },
                6,
            )
            .unwrap();
            let to = Square::new(
                if kind == PieceKind::SoaringEagle {
                    3
                } else {
                    5
                },
                7,
            )
            .unwrap();
            let mut builder = PositionBuilder::new(Color::Black);
            builder.put(from, code).unwrap();
            builder
                .put(mid, PieceCode::new(Color::White, PieceKind::Pawn).unwrap())
                .unwrap();
            let position = builder.finish().unwrap();
            let all = generated_with(&generator, &position);
            let expected: Vec<_> = all
                .iter()
                .copied()
                .filter(|&mv| expected_captures(&position, mv).is_empty())
                .collect();
            let jump = Move {
                from,
                mid: None,
                to,
                promote: false,
            };
            let double = Move {
                mid: Some(mid),
                ..jump
            };
            let jitto = Move { to: from, ..jump };
            assert!(all.contains(&double), "{kind:?}");
            assert!(expected.contains(&jump), "{kind:?}");
            let empty = single_piece(Color::Black, from, code);
            quiets.clear();
            generator.generate_quiets(&empty, &mut base, &mut quiets);
            assert!(quiets.contains(&jitto), "{kind:?}");
            assert_eq!(quiets, generated_with(&generator, &empty));
            quiets.clear();
            quiets.push(jump);
            generator.generate_quiets(&position, &mut base, &mut quiets);
            assert_eq!(quiets[0], jump);
            assert_eq!(quiets[1..], expected);
        }
    }
}

/// 第17条の再成り禁止は、動きの駒種が成れる駒でも元の駒の成否に従う。
#[test]
fn article_17_quiet_generation_never_promotes_an_already_promoted_piece() {
    for kind in [
        PieceKind::GoldGeneral,
        PieceKind::Rook,
        PieceKind::DragonKing,
    ] {
        let board = crate::test_util::position_from_codes(
            Color::Black,
            &[(
                msq(6, 5),
                PieceCode::new_promoted(Color::Black, kind).unwrap(),
            )],
        );
        let mut quiets = Vec::new();
        MoveGenerator::standard().generate_quiets(&board, &mut Vec::new(), &mut quiets);
        let enters_zone = super::mv(msq(6, 5), None, msq(6, 4), false);
        assert_eq!(
            quiets
                .iter()
                .filter(|&&candidate| candidate == enters_zone)
                .count(),
            1,
            "{kind:?}",
        );
        assert!(quiets.iter().all(|mv| !mv.promote));
    }
}
