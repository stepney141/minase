use super::*;
use witnesses::{COLORS, L_G, L_H, WL1, WL1_DEST, WL1_FAR, WL2, WL3_WITH_RECORD};

fn check_la(
    sample: &PositionMoves,
    clear: bool,
    [protected, protected_non_lion, unconditional_non_lion]: [usize; 3],
) -> u32 {
    let position = sample.position(protected);
    // 獅子/非獅子のそれぞれの等式と包含が成立すれば、和の等式も成立する。
    let mut changed = 0;
    for (base, equal_for_lion) in [(protected, false), (unconditional_non_lion, true)] {
        for diff in differences(
            sample.moves_at(base, clear),
            sample.moves_at(protected_non_lion, clear),
        ) {
            if diff.shape.is_lion_move(position) == equal_for_lion
                || diff.left.difference(diff.right) != Versions::NONE
            {
                let (a, b) = pair_codes(all_rules(), (base, protected_non_lion));
                sample.fail_at(
                    "L-A: lion-counter:protected-non-lion did not combine protected non-lion moves and unconditional-non-lion lion moves",
                    base,
                    clear,
                    &[a, b],
                    diff,
                );
            }
            changed += diff.left.changed_count(diff.right);
        }
    }
    changed
}

fn lion_triples(rules: &[RuleCase]) -> impl Iterator<Item = [usize; 3]> + '_ {
    rule_pairs(Change::LionBase(Protected, ProtectedNonLion), rules).map(
        |(protected, protected_non_lion)| {
            let unconditional_non_lion = rule_indices()[&MoveRules {
                lion: UnconditionalNonLion,
                ..rules[protected].rules
            }];
            [protected, protected_non_lion, unconditional_non_lion]
        },
    )
}

fn declared_lion_triples() -> BTreeSet<[Codes; 3]> {
    let base = bit(RuleOption::LionCounterProtected);
    let modifier = bit(RuleOption::LionCounterProtectedNonLion);
    declared_codes(false)
        .into_iter()
        .filter(|code| code.0 & (base | modifier) == base)
        .map(|code| {
            [
                code,
                Codes((code.0 & !base) | modifier),
                Codes((code.0 & !base) | bit(RuleOption::LionCounterUnconditionalNonLion)),
            ]
        })
        .collect()
}

#[test]
fn article_15_29_protected_non_lion_combines_protected_non_lion_and_unconditional_non_lion_lion_moves()
 {
    // D0/D2 の標本と WL1、および名指しの対照 p⁻。
    let controls = [&WL1_DEST, &WL1_FAR];
    let positions: Vec<_> = samples()
        .iter()
        .chain(witnesses::positions(WL1))
        .map(|position| (position, false))
        .chain(witnesses::positions(&controls).map(|position| (position, true)))
        .collect();
    assert!(!positions.is_empty(), "L-A has no positions");
    let rules = all_rules();
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for triple in lion_triples(rules) {
        for &(sample, clear) in &positions {
            changed += check_la(sample, clear, triple);
        }
        checked.insert(triple.map(|index| rules[index].codes));
    }
    assert_coverage("L-A", &checked, &declared_lion_triples());
    assert_eq!(checked.len(), 192);
    println!(
        "L-A: positions={} triples={} changed_moves={changed}",
        positions.len(),
        checked.len()
    );
    witnesses::assert_absolute_count("L-A", 3);
}

fn check_ld(sample: &PositionMoves, index: usize) -> u32 {
    let original = sample.moves(index);
    let cleared = sample.moves_without_record(index);
    if std::ptr::eq(original, cleared) {
        return 0;
    }
    let mut changed = 0;
    for diff in differences(original, cleared) {
        if diff.left.difference(diff.right) != Versions::NONE
            || !diff.shape.takes_lion(sample.position(index))
        {
            move_failure(
                "L-D: clearing the record must only add lion captures (right = p⁻)",
                sample.position(index),
                &[all_rules()[index].codes],
                diff,
            );
        }
        changed += diff.left.changed_count(diff.right);
    }
    changed
}

#[test]
fn article_15_senjishi_only_removes_lion_captures() {
    // 記録の有無を問わず、D0/D2 の全標本と WL1/WL2/WL3 の p と p⁻。
    let positions: Vec<_> = samples()
        .iter()
        .chain(witnesses::positions(
            WL1.iter().chain(WL2).chain(WL3_WITH_RECORD),
        ))
        .collect();
    assert!(!positions.is_empty(), "L-D has no positions");
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for (index, case) in all_rules().iter().enumerate() {
        for &sample in &positions {
            changed += check_ld(sample, index);
        }
        checked.insert(case.codes);
    }
    assert_coverage("L-D", &checked, &declared_codes(false));
    assert_eq!(checked.len(), 576);
    witnesses::assert_ld_witnesses();
    println!(
        "L-D: positions={} sets={} changed_moves={changed}",
        positions.len(),
        checked.len()
    );
}

fn new_lion(position: &Position) -> Option<Square> {
    position.lion_capture_square().filter(|&square| {
        position.piece_at(square).is_some_and(|piece| {
            piece.kind() == Some(PieceKind::Lion)
                && piece.is_promoted()
                && piece.color() == Some(position.side_to_move().opposite())
        })
    })
}

#[test]
fn article_29_unconditional_non_lion_filters_all_non_lion_recaptures() {
    // WL1/WL2 は準備手で先獅子の記録を作った D2。
    let positions: Vec<_> = witnesses::positions(WL1.iter().chain(WL2)).collect();
    assert!(!positions.is_empty(), "L-B has no positions");
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for (index, case) in all_rules()
        .iter()
        .enumerate()
        .filter(|(_, case)| case.rules.lion == UnconditionalNonLion)
    {
        for &sample in &positions {
            let position = sample.position(index);
            let original = sample.moves(index);
            let cleared = sample.moves_without_record(index);
            let new_lion = new_lion(position);
            for entry in cleared {
                let shape = entry.shape;
                let allowed = shape.is_lion_move(position)
                    || shape.lion_captures(position).all(|square| {
                        case.rules.kirin_promotion_recapture && Some(square) == new_lion
                    });
                let expected = if allowed {
                    entry.versions
                } else {
                    Versions::NONE
                };
                let actual = versions_at(original, shape);
                if actual != expected {
                    move_failure(
                        "L-B: filtering p⁻ did not give G(p) (expected vs. actual)",
                        position,
                        &[case.codes],
                        ShapeDiff {
                            shape,
                            left: expected,
                            right: actual,
                        },
                    );
                }
            }
            for diff in differences(original, cleared) {
                if diff.left.difference(diff.right) != Versions::NONE {
                    move_failure("L-B: p adds moves to p⁻", position, &[case.codes], diff);
                }
                changed += diff.left.changed_count(diff.right);
            }
        }
        checked.insert(case.codes);
    }
    let expected = declared_codes(false)
        .into_iter()
        .filter(|code| code.0 & bit(RuleOption::LionCounterUnconditionalNonLion) != 0)
        .collect();
    assert_coverage("L-B", &checked, &expected);
    assert_eq!(checked.len(), 192);
    witnesses::assert_absolute_count("L-B", 12);
    println!(
        "L-B: positions={} sets={} changed_moves={changed}",
        positions.len(),
        checked.len()
    );
}

#[test]
fn article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent() {
    // 記録ありの WL1/WL2/WL3 (D2) と、名指しの対照 p⁻。
    let controls = [&WL1_DEST, &WL1_FAR];
    let positions: Vec<_> = witnesses::positions(WL1.iter().chain(WL2).chain(WL3_WITH_RECORD))
        .map(|sample| (sample, false))
        .chain(witnesses::positions(&controls).map(|sample| (sample, true)))
        .collect();
    assert!(!positions.is_empty(), "L-C has no positions");
    let rules = all_rules();
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for [protected, protected_non_lion, unconditional_non_lion] in lion_triples(rules) {
        for &(sample, clear) in &positions {
            let position = sample.position(protected);
            for other in [protected_non_lion, unconditional_non_lion] {
                for diff in differences(
                    sample.moves_at(protected, clear),
                    sample.moves_at(other, clear),
                ) {
                    let added = diff.right.difference(diff.left);
                    if added == Versions::NONE {
                        continue;
                    }
                    let shape = diff.shape;
                    let lion_move = shape.is_lion_move(position);
                    if other == unconditional_non_lion && !lion_move {
                        continue;
                    }
                    if !lion_move
                        || !shape.lion_captures(position).any(|square| {
                            shape
                                .from
                                .file()
                                .abs_diff(square.file())
                                .max(shape.from.rank().abs_diff(square.rank()))
                                == 1
                        })
                    {
                        sample.fail_at(
                            "L-C: added move does not take an adjacent lion with a lion",
                            protected,
                            clear,
                            &[rules[protected].codes, rules[other].codes],
                            diff,
                        );
                    }
                    changed += added.changed_count(Versions::NONE);
                }
            }
        }
        checked.insert(
            [protected, protected_non_lion, unconditional_non_lion].map(|index| rules[index].codes),
        );
    }
    assert_coverage("L-C", &checked, &declared_lion_triples());
    assert_eq!(checked.len(), 192);
    witnesses::assert_lc_witnesses();
    println!(
        "L-C: positions={} triples={} changed_moves={changed}",
        positions.len(),
        checked.len()
    );
}

#[test]
fn article_14_15_29_kirin_promotion_recapture_exempts_only_the_new_lion_from_senjishi() {
    // WL1/WL2 は D2。p⁻ は kirin-promotion-recapture なしで比較し、第14条が残ることを確かめる。
    let positions: Vec<_> = witnesses::positions(WL2.iter().chain(WL1)).collect();
    compare_position_pairs(
        "L-E",
        &[Change::KirinPromotionRecapture],
        288,
        positions,
        |sample, (base, kirin_promotion_recapture)| {
            let position = sample.position(base);
            let new_lion = new_lion(position);
            let with_kirin_promotion_recapture = sample.moves(kirin_promotion_recapture);
            let codes = [
                all_rules()[base].codes,
                all_rules()[kirin_promotion_recapture].codes,
            ];
            let mut changed = 0;
            for diff in differences(sample.moves(base), with_kirin_promotion_recapture) {
                if diff.left.difference(diff.right) != Versions::NONE
                    || !diff
                        .shape
                        .lion_captures(position)
                        .any(|square| Some(square) == new_lion)
                {
                    move_failure(
                        "L-E: kirin-promotion-recapture changed a move other than adding a capture of the new lion",
                        position,
                        &codes,
                        diff,
                    );
                }
                changed += diff.left.changed_count(diff.right);
            }
            let cleared = sample.moves_without_record(base);
            if let Some(diff) = differences(
                cleared,
                sample.moves_without_record(kirin_promotion_recapture),
            )
            .next()
            {
                sample.fail_at(
                    "L-E: kirin-promotion-recapture changed a move in p⁻",
                    base,
                    true,
                    &codes,
                    diff,
                );
            }
            if let Some(square) = new_lion {
                for diff in differences(cleared, with_kirin_promotion_recapture) {
                    if diff.shape.lion_captures(position).eq([square]) {
                        move_failure(
                            "L-E: taking only the new lion differs from p⁻ without kirin-promotion-recapture",
                            position,
                            &codes,
                            diff,
                        );
                    }
                }
            }
            changed
        },
    );
    witnesses::assert_absolute_count("L-E", 10);
}

#[test]
fn article_16_29_per_step_protection_only_adds_two_stage_pawn_or_go_between_recaptures() {
    // WL1/WL3 (D0/D2)。U2 は足の断定だけを除き、この集合の包含は除かない。
    // witnesses.md 28/30/32/34/36/38: 記録ありを含め、増分と対照を名指しする。
    for side in COLORS {
        let mut rows = 0;
        for row in L_G {
            let take = witnesses::named_move(row.take, side);
            let sample = row.fixture.at(side);
            for (index, case) in all_rules().iter().enumerate() {
                assert_named(
                    "L-F: named capture (expected vs. actual)",
                    sample.position(index),
                    case.codes,
                    take,
                    if case.rules.per_step_protection {
                        row.on
                    } else {
                        row.off
                    },
                    versions_at(sample.moves(index), take.into()),
                );
            }
            rows += 1;
        }
        assert_eq!(rows, 6, "L-F {side:?}: absolute rows");
    }

    let fixtures: Vec<_> = WL1
        .iter()
        .copied()
        .chain(L_G.iter().map(|case| case.fixture))
        .collect();
    compare_position_pairs(
        "L-F",
        &[Change::PerStepProtection],
        288,
        witnesses::positions(&fixtures),
        |sample, (base, per_step_protection)| {
            let position = sample.position(base);
            let mut changed = 0;
            for diff in differences(sample.moves(base), sample.moves(per_step_protection)) {
                let [first, second] =
                    position
                        .captured_squares(diff.shape.candidate())
                        .map(|square| {
                            square
                                .and_then(|square| position.piece_at(square))
                                .and_then(|piece| piece.kind())
                        });
                if diff.left.difference(diff.right) != Versions::NONE
                    || !matches!(first, Some(PieceKind::Pawn | PieceKind::GoBetween))
                    || second != Some(PieceKind::Lion)
                {
                    move_failure(
                        "L-F: per-step-protection did not only add two-stage captures of pawn/go-between then lion",
                        position,
                        &[
                            all_rules()[base].codes,
                            all_rules()[per_step_protection].codes,
                        ],
                        diff,
                    );
                }
                changed += diff.left.changed_count(diff.right);
            }
            changed
        },
    );
}

#[derive(Default)]
struct NamedLegal {
    base: Vec<Move>,
    moves: Vec<Move>,
}

impl NamedLegal {
    fn versions(&mut self, generator: &MoveGenerator, position: &Position, mv: Move) -> Versions {
        let mut versions = 0;
        for (promote, version) in [(false, Versions::PLAIN), (true, Versions::PROMOTED)] {
            if generator.is_legal_move(
                position,
                Move { promote, ..mv },
                &mut self.base,
                &mut self.moves,
            ) {
                versions |= version.0;
            }
        }
        Versions(versions)
    }
}

fn assert_named(
    reason: &str,
    position: &Position,
    codes: Codes,
    mv: Move,
    expected: Versions,
    actual: Versions,
) {
    if actual != expected {
        move_failure(
            reason,
            position,
            &[codes],
            ShapeDiff {
                shape: mv.into(),
                left: expected,
                right: actual,
            },
        );
    }
}

#[test]
fn article_13_16_29_per_step_protection_matches_jump_after_removing_the_intermediate_piece() {
    // D0/D2。U2 に当たる非獅子と始点に隣接する標的はこの表に入れない。
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    let mut named_checks = 0;
    let mut legal = NamedLegal::default();
    for row in L_G {
        for side in COLORS {
            let take = witnesses::named_move(row.take, side);
            let jump = Move { mid: None, ..take };
            let sample = row.fixture.at(side);
            for (index, case) in all_rules().iter().enumerate() {
                let position = sample.position(index);
                let transformed = without_record(&without_piece(position, take.mid.unwrap()));
                let generator = MoveGenerator::new(case.rules);
                let with_middle = legal.versions(&generator, position, take);
                let without_middle = legal.versions(&generator, &transformed, jump);
                let expected = if case.rules.per_step_protection || !row.supports {
                    without_middle
                } else {
                    Versions::NONE
                };
                assert_named(
                    "L-G: transformed jump relation (expected vs. actual)",
                    position,
                    case.codes,
                    take,
                    expected,
                    with_middle,
                );
                assert_named(
                    "L-G: named capture (expected vs. actual)",
                    position,
                    case.codes,
                    take,
                    if case.rules.per_step_protection {
                        row.on
                    } else {
                        row.off
                    },
                    with_middle,
                );
                assert_named(
                    "L-G: jump in (p⊖x)⁻ (expected vs. actual)",
                    &transformed,
                    case.codes,
                    jump,
                    row.jump,
                    without_middle,
                );
                named_checks += 2;
                if let Some(expected) = row.untransformed_jump {
                    let actual = legal.versions(&generator, position, jump);
                    assert_named(
                        "L-G: jump in p (expected vs. actual)",
                        position,
                        case.codes,
                        jump,
                        expected,
                        actual,
                    );
                    named_checks += 1;
                }
                checked.insert(case.codes);
                changed += with_middle.changed_count(without_middle);
            }
        }
    }
    assert_coverage("L-G", &checked, &declared_codes(false));
    assert_eq!(checked.len(), 576);
    // witnesses.md 28〜40: 両色の捕獲、変換後の跳びと、元の盤での跳びの対照。
    assert_eq!(named_checks, 26 * checked.len(), "L-G: named move rows");
    println!(
        "L-G: positions={} position_move_rows={} sets={} changed_moves={changed}",
        L_G.len() * COLORS.len(),
        named_checks / checked.len(),
        checked.len()
    );
}

#[test]
fn article_16_tsukegui_overrides_protection_and_senjishi() {
    // D0/D2。U1 は第1段階の獅子自体が lion-counter:protected で先獅子に守られる付け喰いだけを除く。
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    let mut named_checks = 0;
    let mut legal = NamedLegal::default();
    for &(fixture, text, expected) in L_H {
        for side in COLORS {
            let mv = witnesses::named_move(text, side);
            let sample = fixture.at(side);
            for (index, case) in all_rules().iter().enumerate() {
                let position = sample.position(index);
                let generator = MoveGenerator::new(case.rules);
                let actual = legal.versions(&generator, position, mv);
                assert_named(
                    "L-H: named capture (expected vs. actual)",
                    position,
                    case.codes,
                    mv,
                    expected,
                    actual,
                );
                named_checks += 1;
                if expected == Versions::PLAIN && position.lion_capture_square().is_some() {
                    let cleared = without_record(position);
                    let control = legal.versions(&generator, &cleared, mv);
                    assert_named(
                        "L-H: named capture in p⁻ (expected vs. actual)",
                        &cleared,
                        case.codes,
                        mv,
                        expected,
                        control,
                    );
                    named_checks += 1;
                    changed += actual.changed_count(control);
                }
                checked.insert(case.codes);
            }
        }
    }
    assert_coverage("L-H", &checked, &declared_codes(false));
    assert_eq!(checked.len(), 576);
    // witnesses.md 41〜48: 両色の p と、記録つきの証人から記録だけを消した p⁻。
    assert_eq!(named_checks, 16 * checked.len(), "L-H: named move rows");
    println!(
        "L-H: position_move_rows={} sets={} changed_moves={changed}",
        named_checks / checked.len(),
        checked.len()
    );
}
