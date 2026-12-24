//! [`search_captures`](crate::movegen::search_captures)の探索専用生成の契約を検査する。
use super::*;
use crate::Bitboard;
use crate::movegen::{CaptureCache, CaptureCandidate};
use crate::test_util::{capture_test_positions, capture_test_rules, position_from_codes};

fn special_capture_order_position() -> Position {
    use crate::PieceCode;
    use Color::{Black, White};
    use PieceKind::{HornedFalcon, Lion, Pawn, SoaringEagle};

    // 2枚の獅子と角鷹・飛鷲の各起点から、相手の歩兵を取れる。
    let pawn = PieceCode::new(White, Pawn).unwrap();
    let lion = PieceCode::new(Black, Lion).unwrap();
    position_from_codes(
        Black,
        &[
            (msq(3, 4), lion),
            (msq(3, 3), pawn),
            (msq(3, 9), lion),
            (msq(3, 8), pawn),
            (
                msq(7, 4),
                PieceCode::new_promoted(Black, HornedFalcon).unwrap(),
            ),
            (msq(7, 3), pawn),
            (
                msq(8, 9),
                PieceCode::new_promoted(Black, SoaringEagle).unwrap(),
            ),
            (msq(9, 8), pawn),
        ],
    )
}

// 公開捕獲の集合・順序・捕獲升を保存する。期待値は公開APIの契約による。
#[test]
fn split_captures_preserve_public_order_and_captured_squares() {
    for rules in capture_test_rules() {
        let generator = MoveGenerator::new(rules);
        for position in capture_test_positions()
            .into_iter()
            .chain([special_capture_order_position()])
        {
            let enemy = position.pieces_of(position.side_to_move().opposite());
            let mut capturers = Vec::new();
            let _ = generator.collect_ordinary_capturers(&position, enemy, &mut capturers);
            let mut ordinary = Vec::new();
            generator
                .emit_ordinary_captures(&position, &capturers, enemy, &mut |c| ordinary.push(c));
            let mut special = Vec::new();
            generator.generate_special_captures(&position, &mut |c| special.push(c));

            let public = generated_captures_with(&generator, &position);
            let order_key = |mv: &Move| {
                (
                    position.piece_at(mv.from).unwrap().kind().unwrap().index(),
                    mv.from.raw_index(),
                )
            };
            let inversion = public
                .windows(2)
                .find(|pair| order_key(&pair[0]) > order_key(&pair[1]));
            assert_eq!(inversion, None, "public order: {rules:?}, {position:?}");

            let (expected_special, expected_ordinary): (Vec<_>, Vec<_>) = public
                .into_iter()
                .map(|mv| CaptureCandidate {
                    mv,
                    piece: position.piece_at(mv.from).unwrap(),
                    captured: position.captured_squares(mv),
                })
                .partition(|c| TWO_STAGE_KINDS.contains(&c.piece.kind().unwrap()));
            assert_eq!(
                ordinary, expected_ordinary,
                "ordinary: {rules:?}, {position:?}"
            );
            assert_eq!(
                special, expected_special,
                "special: {rules:?}, {position:?}"
            );
        }
    }
}

/// [`MoveGenerator::emit_ordinary_captures`]の部分列の契約を検査する。
#[test]
fn ordinary_targets_select_exactly_the_public_subsequence() {
    let mut state = 0x6275_6666_6572_u64;
    for rules in capture_test_rules() {
        let generator = MoveGenerator::new(rules);
        for position in capture_test_positions() {
            let enemy = position.pieces_of(position.side_to_move().opposite());
            let mut all = Vec::new();
            let mut capturers = Vec::new();
            let _ = generator.collect_ordinary_capturers(&position, enemy, &mut capturers);
            generator.emit_ordinary_captures(&position, &capturers, enemy, &mut |c| all.push(c));
            let mut masks = vec![Bitboard::EMPTY, enemy];
            masks.extend(enemy.into_iter().map(|s| Bitboard::from_squares([s])));
            for _ in 0..8 {
                masks.push(Bitboard::from_squares(enemy.into_iter().filter(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state & 1 != 0
                })));
            }
            for targets in masks {
                let mut actual = Vec::new();
                generator.emit_ordinary_captures(&position, &capturers, targets, &mut |c| {
                    actual.push(c)
                });
                let mut restricted = Vec::new();
                let reachable =
                    generator.collect_ordinary_capturers(&position, targets, &mut restricted);
                assert_eq!(reachable, ordinary_targets_reference(&position, targets));
                let mut recollected = Vec::new();
                generator.emit_ordinary_captures(&position, &restricted, targets, &mut |c| {
                    recollected.push(c)
                });
                assert_eq!(
                    actual, recollected,
                    "collecting a subset preserves its captures"
                );
                let expected: Vec<_> = all
                    .iter()
                    .copied()
                    .filter(|c| targets.contains(c.mv.to))
                    .collect();
                assert_eq!(actual, expected, "rules={rules:?}, targets={targets:?}");
            }
        }
    }
}

/// [`MoveGenerator::is_legal_capture`]の契約に従い、合法性の正を公開生成に置く。
/// 全合法手、成りと経由升を変えた候補、および空升と相手駒からの候補を照合する。
#[test]
fn tt_capture_validation_matches_filtered_public_captures() {
    for rules in capture_test_rules() {
        let generator = MoveGenerator::new(rules);
        let mut raw = CaptureCache::default();
        for position in capture_test_positions() {
            let mut captures = Vec::new();
            generator.generate_captures(&position, &mut captures);
            let mut candidates = Vec::new();
            generator.generate_moves(&position, &mut candidates);
            let originals = candidates.clone();
            for mv in originals {
                candidates.push(Move {
                    promote: !mv.promote,
                    ..mv
                });
                candidates.push(Move {
                    mid: Some(mv.from),
                    ..mv
                });
            }
            if let Some(&mv) = captures.first() {
                for from in Square::all() {
                    candidates.push(Move { from, ..mv });
                }
            }
            for mv in candidates {
                assert_eq!(
                    generator.is_legal_capture(&position, mv, &mut raw),
                    captures.contains(&mv)
                        && !MoveGenerator::is_excluded_lion_capture(&position, mv),
                    "rules={rules:?}, mv={mv:?}",
                );
            }
        }
    }
}

/// [`MoveGenerator::is_excluded_lion_capture`]の条件の各境界と対象外の特殊駒を検査する。
#[test]
fn lion_capture_exclusion_keeps_igui_double_stop_and_jump() {
    use crate::test_util::{position_from_codes, sq};
    for color in Color::ALL {
        for kind in [
            PieceKind::Lion,
            PieceKind::HornedFalcon,
            PieceKind::SoaringEagle,
        ] {
            let from = sq(5, 5);
            let mid = sq(5, 6);
            let victim = sq(6, 6);
            let empty = sq(4, 6);
            let friendly = sq(4, 5);
            let piece = match kind {
                PieceKind::Lion => crate::PieceCode::new(color, kind).unwrap(),
                _ => crate::PieceCode::new_promoted(color, kind).unwrap(),
            };
            let position = position_from_codes(
                color,
                &[
                    (from, piece),
                    (
                        mid,
                        crate::PieceCode::new(color.opposite(), PieceKind::Pawn).unwrap(),
                    ),
                    (
                        victim,
                        crate::PieceCode::new(color.opposite(), PieceKind::Pawn).unwrap(),
                    ),
                    (
                        friendly,
                        crate::PieceCode::new(color, PieceKind::Pawn).unwrap(),
                    ),
                ],
            );
            for (via, to, excluded) in [
                (Some(mid), empty, kind == PieceKind::Lion),
                (Some(mid), from, false),
                (Some(mid), victim, false),
                (None, mid, false),
                (None, victim, false),
                (Some(empty), victim, false),
                (Some(friendly), empty, false),
                (Some(mid), friendly, false),
            ] {
                let mv = Move {
                    from,
                    mid: via,
                    to,
                    promote: false,
                };
                assert_eq!(
                    MoveGenerator::is_excluded_lion_capture(&position, mv),
                    excluded,
                    "color={color:?}, kind={kind:?}, mv={mv:?}"
                );
            }
        }
    }
}

/// 公開の駒別疑似利きを使い、通常駒が届く対象升の和を独立に求める。
pub(super) fn ordinary_targets_reference(position: &Position, allowed: Bitboard) -> Bitboard {
    let mut targets = Bitboard::EMPTY;
    for from in position.pieces_of(position.side_to_move()) {
        let kind = position.piece_at(from).unwrap().kind().unwrap();
        if !TWO_STAGE_KINDS.contains(&kind) {
            targets |= position.piece_control(from) & allowed;
        }
    }
    targets
}
