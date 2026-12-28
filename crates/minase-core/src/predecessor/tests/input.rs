use super::*;
use crate::predecessor::membership;

/// [`predecessor`](crate::predecessor)の由来別在庫の条件とchu-shogi.md第5条により、歩兵12枚を超える入力を拒否する。
#[test]
fn article_5_material_overflow_reports_origin_and_owner() {
    for color in Color::ALL {
        let pawns: Vec<_> = (0..13)
            .map(|i| (sq(i % 12, i / 12), color, PieceKind::Pawn))
            .collect();
        let target = position(color, &pawns);
        assert_eq!(
            PredecessorGenerator::standard().generate_predecessors(&target),
            Err(PredecessorError::MaterialExceedsInitial {
                color,
                origin: PieceKind::Pawn,
                found: 13,
                maximum: 12
            })
        );
    }
}

/// [`predecessor`](crate::predecessor)の由来別在庫の条件とchu-shogi.md第9条により、成獅子は麒麟、成金は歩兵の在庫を使う。
#[test]
fn article_9_promoted_material_has_its_own_origin() {
    let generator = PredecessorGenerator::standard();
    let target = position_from_codes(
        Color::Black,
        &[
            (
                sq(0, 0),
                PieceCode::new(Color::Black, PieceKind::Lion).unwrap(),
            ),
            (
                sq(1, 0),
                PieceCode::new_promoted(Color::Black, PieceKind::Lion).unwrap(),
            ),
        ],
    );
    assert_eq!(generator.generate_predecessors(&target), Ok(Vec::new()));
    let mut pieces: Vec<_> = (0..12)
        .map(|file| {
            (
                sq(file, 0),
                PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
            )
        })
        .collect();
    pieces.extend((0..2).map(|file| {
        (
            sq(file, 1),
            PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap(),
        )
    }));
    let target = position_from_codes(Color::Black, &pieces);
    assert_eq!(generator.generate_predecessors(&target), Ok(Vec::new()));
    pieces.push((
        sq(2, 1),
        PieceCode::new(Color::Black, PieceKind::Pawn).unwrap(),
    ));
    assert_eq!(
        generator.generate_predecessors(&position_from_codes(Color::Black, &pieces)),
        Err(PredecessorError::MaterialExceedsInitial {
            color: Color::Black,
            origin: PieceKind::Pawn,
            found: 13,
            maximum: 12
        })
    );
}

/// [`predecessor`](crate::predecessor)の集合Aの保留条件を検査する。promotion:zone-with-entry-delayで各側高々1個とする待機からはdeferred-pawn-last-rank-onlyの歩兵を除く。
#[test]
fn article_30_deferred_state_must_match_promotion_rules() {
    for color in Color::ALL {
        let rank = if color == Color::Black { 9 } else { 2 };
        let squares = [sq(4, rank), sq(5, rank)];
        let recovery = MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..MoveRules::standard()
        };
        let zone_delay = MoveRules {
            promotion: PromotionRule::ZoneWithEntryDelay,
            ..MoveRules::standard()
        };
        let golds = squares.map(|s| (s, PieceCode::new(color, PieceKind::GoldGeneral).unwrap()));
        let target = deferred_position(color, &golds, &squares);
        for rules in [
            MoveRules::standard(),
            MoveRules {
                deferred_pawn_last_rank_only: true,
                ..MoveRules::standard()
            },
            zone_delay,
        ] {
            assert_eq!(
                PredecessorGenerator::new(rules).generate_predecessors(&target),
                Err(PredecessorError::RuleStateMismatch),
                "{color:?} golds, {rules:?}"
            );
        }
        assert_eq!(
            PredecessorGenerator::new(recovery).generate_predecessors(&target),
            Ok(Vec::new()),
            "{color:?} golds, {recovery:?}"
        );

        let pawns = squares.map(|s| (s, PieceCode::new(color, PieceKind::Pawn).unwrap()));
        let target = deferred_position(color, &pawns, &squares);
        for rules in [MoveRules::standard(), recovery, zone_delay] {
            let rules = MoveRules {
                deferred_pawn_last_rank_only: true,
                ..rules
            };
            assert_eq!(
                PredecessorGenerator::new(rules).generate_predecessors(&target),
                Ok(Vec::new()),
                "{color:?} pawns, {rules:?}"
            );
        }
        assert_eq!(
            PredecessorGenerator::new(zone_delay).generate_predecessors(&target),
            Err(PredecessorError::RuleStateMismatch),
            "{color:?} pawns, {zone_delay:?}"
        );
    }
}

/// 集合Aでは、直前に取った駒と取られた側の獅子の在庫が先獅子の記録と整合する。
#[test]
fn lion_record_membership_checks_occupancy_and_lion_stock() {
    let record = sq(5, 5);
    let origin = sq(4, 5);
    let rook = PieceCode::new(Color::Black, PieceKind::Rook).unwrap();
    let lion = PieceCode::new(Color::Black, PieceKind::Lion).unwrap();
    let promoted = |kind| PieceCode::new_promoted(Color::Black, kind).unwrap();
    let cases: &[(&[_], bool)] = &[
        (&[(record, rook)], true),
        (&[(record, promoted(PieceKind::Lion))], true),
        (&[(origin, promoted(PieceKind::HornedFalcon))], true),
        (&[(origin, promoted(PieceKind::SoaringEagle))], true),
        (&[(record, lion)], false),
        (&[(origin, rook)], false),
        (
            &[
                (record, rook),
                (
                    sq(0, 0),
                    PieceCode::new(Color::White, PieceKind::Lion).unwrap(),
                ),
                (
                    sq(1, 0),
                    PieceCode::new(Color::White, PieceKind::Kirin).unwrap(),
                ),
            ],
            false,
        ),
    ];
    for &(pieces, admissible) in cases {
        let mut target = position_from_codes(Color::White, pieces);
        target.set_lion_capture(Some(record)).unwrap();
        let expected = if admissible {
            Ok(())
        } else {
            Err(PredecessorError::InvalidLionState)
        };
        assert_eq!(
            membership(MoveRules::standard(), &target),
            expected,
            "{pieces:?}"
        );
    }
}

#[test]
fn generator_rejects_invalid_lion_membership_before_enumeration() {
    let record = sq(5, 5);
    let mut target = position(Color::White, &[(record, Color::Black, PieceKind::Lion)]);
    target.set_lion_capture(Some(record)).unwrap();
    assert_eq!(
        PredecessorGenerator::standard().generate_predecessors(&target),
        Err(PredecessorError::InvalidLionState)
    );
}

#[test]
fn admissible_position_without_a_last_mover_has_no_predecessors() {
    // 盤上に直前着手側の駒がなく、戻す着手がない。
    let target = position(Color::Black, &[(sq(0, 0), Color::Black, PieceKind::Lion)]);
    assert!(checked(MoveRules::standard(), &target).is_empty());
}
