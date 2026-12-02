use super::*;

fn check_la(sample: &PositionMoves, [l0, l4, l1]: [usize; 3]) -> u32 {
    // 獅子/非獅子のそれぞれの等式と包含が成立すれば、和の等式も成立する。
    let mut changed = 0;
    for (base, equal_for_lion) in [(l0, false), (l1, true)] {
        for diff in differences(sample.moves(base), sample.moves(l4)) {
            if diff.shape.is_lion_move(&sample.position) == equal_for_lion
                || diff.left.difference(diff.right) != Versions::NONE
            {
                let (a, b) = pair_codes(all_rules(), (base, l4));
                move_failure(
                    "L-A: L4 did not combine L0 non-lion and L1 lion moves",
                    &sample.position,
                    &[a, b],
                    diff,
                );
            }
            changed += diff.left.changed_count(diff.right);
        }
    }
    changed
}

#[test]
fn article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves() {
    // D0/D2 の標本について L2、L3、P 群を固定する。
    let rules = all_rules();
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for (l0, l4) in rule_pairs(Change::LionBase(L0, L4), rules) {
        let l1 = rule_indices()[&MoveRules {
            lion: L1,
            ..rules[l0].rules
        }];
        for sample in samples() {
            changed += check_la(sample, [l0, l4, l1]);
        }
        checked.insert([rules[l0].codes, rules[l4].codes, rules[l1].codes]);
    }
    let base = bit(RuleCode::L0);
    let modifier = bit(RuleCode::L4);
    let expected = declared_codes(false)
        .into_iter()
        .filter(|code| code.0 & (base | modifier) == base)
        .map(|code| {
            [
                code,
                Codes(code.0 | modifier),
                Codes((code.0 & !base) | bit(RuleCode::L1)),
            ]
        })
        .collect();
    assert_coverage("L-A", &checked, &expected);
    assert_eq!(checked.len(), 192);
    println!(
        "L-A: positions={} triples={} changed_moves={changed}",
        samples().len(),
        checked.len()
    );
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
            || !diff.shape.takes_lion(&sample.position)
        {
            move_failure(
                "L-D: clearing the record must only add lion captures (right = p⁻)",
                &sample.position,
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
    // 記録の有無を問わず、D0/D2 の全標本で p と p⁻ を比べる。
    let mut checked = BTreeSet::new();
    let mut changed = 0;
    for (index, case) in all_rules().iter().enumerate() {
        for sample in samples() {
            changed += check_ld(sample, index);
        }
        checked.insert(case.codes);
    }
    assert_coverage("L-D", &checked, &declared_codes(false));
    assert_eq!(checked.len(), 576);
    println!(
        "L-D: positions={} sets={} changed_moves={changed}",
        samples().len(),
        checked.len()
    );
}
