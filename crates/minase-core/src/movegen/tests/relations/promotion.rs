use super::*;
use crate::Color;
use crate::promotion::PromotionChoice::{self, NoPromotion, PromotionForced, PromotionOptional};
use PieceKind::*;
use PromotionRule::{P0, P1, P2};

#[test]
fn article_17_18_two_stage_moves_never_promote() {
    // D0/D2。P-A の種類・敵陣の条件は成りの判定の層で検査する。
    let mut checked = BTreeSet::new();
    for (index, case) in all_rules().iter().enumerate() {
        for sample in samples() {
            for entry in sample.moves(index) {
                if entry.shape.mid.is_some() && entry.versions.can_promote() {
                    move_failure(
                        "P-A: two-stage move can promote",
                        &sample.position,
                        &[case.codes],
                        ShapeDiff {
                            shape: entry.shape,
                            left: entry.versions,
                            right: Versions::PLAIN,
                        },
                    );
                }
            }
        }
        checked.insert(case.codes);
    }
    assert_coverage("P-A", &checked, &declared_codes(false));
    println!(
        "P-A (legal moves): positions={} sets={} changed_moves=0",
        samples().len(),
        checked.len()
    );
}

fn check_p6(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    let left = sample.moves(pair.0);
    let right = sample.moves(pair.1);
    let last_rank = if sample.position.side_to_move() == Color::Black {
        11
    } else {
        0
    };
    let mut changed = 0;
    let (a, b) = pair_codes(all_rules(), pair);
    for (base, plus_p6) in left.iter().zip(right) {
        if base.shape != plus_p6.shape {
            let diff = if base.shape < plus_p6.shape {
                ShapeDiff {
                    shape: base.shape,
                    left: base.versions,
                    right: Versions::NONE,
                }
            } else {
                ShapeDiff {
                    shape: plus_p6.shape,
                    left: Versions::NONE,
                    right: plus_p6.versions,
                }
            };
            move_failure(
                "P-B: P6 changed the set of shapes",
                &sample.position,
                &[a, b],
                diff,
            );
        }
        let expected = if base.versions == Versions::BOTH
            && base.shape.to.rank() == last_rank
            && matches!(
                sample.position.piece_at(base.shape.from).unwrap().kind(),
                Some(Pawn | Lance)
            ) {
            Versions::PROMOTED
        } else {
            base.versions
        };
        if expected != plus_p6.versions {
            move_failure(
                "P-B: P6 did not remove exactly the required unpromoted versions (expected vs. actual under P6)",
                &sample.position,
                &[a, b],
                ShapeDiff {
                    shape: base.shape,
                    left: expected,
                    right: plus_p6.versions,
                },
            );
        }
        changed += base.versions.changed_count(plus_p6.versions);
    }
    if let Some(entry) = left.get(right.len()) {
        move_failure(
            "P-B: P6 removed a shape",
            &sample.position,
            &[a, b],
            ShapeDiff {
                shape: entry.shape,
                left: entry.versions,
                right: Versions::NONE,
            },
        );
    }
    if let Some(entry) = right.get(left.len()) {
        move_failure(
            "P-B: P6 added a shape",
            &sample.position,
            &[a, b],
            ShapeDiff {
                shape: entry.shape,
                left: Versions::NONE,
                right: entry.versions,
            },
        );
    }
    changed
}

#[test]
fn article_18_30_p6_removes_only_eligible_unpromoted_versions() {
    // D0/D2。P-B 後半の集合の等式は、成りの判定だけでは検査できない。
    compare_sample_pairs("P-B (legal moves)", &[Change::P6], 288, |_| true, check_p6);
}

// 第9〜12条と relations.md の表で固定した段差と代表の筋。
// V=6筋のまま、D=1筋から 1+|d| 筋、H=6筋から 6+n 筋。
#[derive(Clone, Copy)]
enum Path {
    Vertical,
    Diagonal,
    Horizontal(u8),
}
use Path::{Diagonal as D, Horizontal as H, Vertical as V};
type Band = (i8, i8, Path);
const STEP: &[Band] = &[(-1, -1, V), (1, 1, V)];
const STEP_H: &[Band] = &[(-1, -1, V), (1, 1, V), (0, 0, H(1))];
const ELEPHANT: &[Band] = &[(-1, -1, D), (1, 1, V), (0, 0, H(1))];
const TIGER: &[Band] = &[(-1, -1, V), (1, 1, D), (0, 0, H(1))];
const V_RUN: &[Band] = &[(-11, -1, V), (1, 11, V)];
const V_RUN_H: &[Band] = &[(-11, -1, V), (1, 11, V), (0, 0, H(1))];
const D_RUN: &[Band] = &[(-11, -1, D), (1, 11, D)];
const D_RUN_H: &[Band] = &[(-11, -1, D), (1, 11, D), (0, 0, H(1))];
const HORSE: &[Band] = &[
    (-11, -2, D),
    (2, 11, D),
    (-1, -1, V),
    (1, 1, V),
    (0, 0, H(1)),
];
const LION: &[Band] = &[(-2, -1, V), (1, 2, V), (0, 0, H(1))];
const FALCON: &[Band] = &[(-11, -1, V), (1, 2, V), (3, 11, D), (0, 0, H(1))];

const UNPROMOTED: &[(PieceKind, &[Band])] = &[
    (King, STEP_H),
    (GoldGeneral, STEP_H),
    (DrunkElephant, ELEPHANT),
    (BlindTiger, TIGER),
    (Rook, V_RUN_H),
    (DragonKing, V_RUN_H),
    (VerticalMover, V_RUN_H),
    (FreeKing, V_RUN_H),
    (ReverseChariot, V_RUN),
    (DragonHorse, HORSE),
    (SilverGeneral, &[(-1, -1, D), (1, 1, V)]),
    (CopperGeneral, STEP),
    (FerociousLeopard, STEP),
    (GoBetween, STEP),
    (SideMover, STEP_H),
    (Pawn, &[(1, 1, V)]),
    (Lance, &[(1, 11, V)]),
    (Bishop, D_RUN),
    (
        Kirin,
        &[(-2, -2, V), (-1, -1, D), (1, 1, D), (2, 2, V), (0, 0, H(2))],
    ),
    (
        Phoenix,
        &[(-2, -2, D), (-1, -1, V), (1, 1, V), (2, 2, D), (0, 0, H(1))],
    ),
    (Lion, LION),
];
const PROMOTED: &[(PieceKind, &[Band])] = &[
    (CrownPrince, STEP_H),
    (GoldGeneral, STEP_H),
    (DrunkElephant, ELEPHANT),
    (Bishop, D_RUN),
    (DragonHorse, HORSE),
    (DragonKing, V_RUN_H),
    (FreeKing, V_RUN_H),
    (FlyingStag, V_RUN_H),
    (Rook, V_RUN_H),
    (VerticalMover, V_RUN_H),
    (WhiteHorse, V_RUN),
    (Whale, V_RUN),
    (FlyingOx, V_RUN),
    (FreeBoar, D_RUN_H),
    (SideMover, STEP_H),
    (HornedFalcon, FALCON),
    (SoaringEagle, V_RUN_H),
    (Lion, LION),
];

#[derive(Clone, Copy, Debug)]
struct Input {
    color: Color,
    kind: PieceKind,
    promoted: bool,
    from: Square,
    to: Square,
    from_rank: i8,
    to_rank: i8,
    capture: bool,
    deferred: bool,
}

impl Input {
    fn eligible(self) -> bool {
        !self.promoted && !matches!(self.kind, King | FreeKing | Lion)
    }

    fn in_scope(self, rules: MoveRules) -> bool {
        // 表 I は全規則の組で到達可能。表 IV/V は待機・保留が成立する組だけ。
        if !self.deferred {
            return true;
        }
        let p2_entry_rank = match self.kind {
            Rook | DragonKing | VerticalMover | ReverseChariot | DragonHorse | Lance | Bishop => 1,
            Kirin | Phoenix => 3,
            _ => 4,
        };
        match rules.promotion {
            P0 => rules.p5 && self.kind == Pawn,
            P1 => true,
            P2 => self.from_rank >= p2_entry_rank || rules.p5 && self.kind == Pawn,
        }
    }

    fn is_quiet_last_rank(self) -> bool {
        !self.capture && self.to_rank == 1
    }

    fn u3_excludes_relief(self, rules: MoveRules) -> bool {
        // U3 (P-C): 第19条第1項、第30条P2/P3/P4。
        // docs/proposals/rulebook-readings.md「P2の待機と最奥段の救済の併用」。
        self.deferred && rules.promotion == P2 && self.is_quiet_last_rank()
    }

    fn u4_excludes_pawn_choice(self, rules: MoveRules) -> bool {
        // U4 (P-E): 第18条第5項、第19条第1項、第30条P1/P5と表末尾の注記。
        // 設計書「規則書が決めない場合」。保留歩兵の取らない最奥段の主張だけ除外。
        rules.promotion == P1 && self.is_quiet_last_rank()
    }
}

struct DecisionCase {
    input: Input,
    result: OnceLock<DecisionRow>,
}

struct DecisionRow {
    choices: [Option<PromotionChoice>; P_RULE_COUNT],
    calls: usize,
}

fn promotion_rules() -> &'static [RuleCase] {
    &all_rules()[..P_RULE_COUNT] // 獅子は L0 固定。
}

impl DecisionCase {
    fn decisions(&self) -> &DecisionRow {
        self.result.get_or_init(|| {
            let i = self.input;
            let mut calls = 0;
            let choices = std::array::from_fn(|index| {
                let rules = promotion_rules()[index].rules;
                i.in_scope(rules).then(|| {
                    calls += 1;
                    rules.promotion_choice_for(
                        i.color, i.kind, i.promoted, i.from, i.to, i.capture, i.deferred,
                    )
                })
            });
            DecisionRow { choices, calls }
        })
    }
}

fn decision_cases() -> &'static [DecisionCase] {
    static CASES: std::sync::LazyLock<Vec<DecisionCase>> = std::sync::LazyLock::new(|| {
        let mut cases = Vec::with_capacity(15_560);
        for color in [Color::Black, Color::White] {
            for (promoted, kinds) in [(false, UNPROMOTED), (true, PROMOTED)] {
                for &(kind, bands) in kinds {
                    for &(lo, hi, path) in bands {
                        for d in lo..=hi {
                            for from_rank in 1..=12 {
                                let to_rank = from_rank - d;
                                if !(1..=12).contains(&to_rank) {
                                    continue;
                                }
                                let (file_a, file_b) = match path {
                                    V => (6, 6),
                                    D => (1, 1 + d.unsigned_abs()),
                                    H(n) => (6, 6 + n),
                                };
                                let make = |file, rank| {
                                    let square = Square::new(12 - file, (12 - rank) as u8).unwrap();
                                    if color == Color::White {
                                        swap_square(square)
                                    } else {
                                        square
                                    }
                                };
                                for capture in [false, true] {
                                    let input = Input {
                                        color,
                                        kind,
                                        promoted,
                                        from: make(file_a, from_rank),
                                        to: make(file_b, to_rank),
                                        from_rank,
                                        to_rank,
                                        capture,
                                        deferred: false,
                                    };
                                    // 表 I。印ありの表 IV/V は到達可能な始点だけを加える。
                                    cases.push(DecisionCase {
                                        input,
                                        result: OnceLock::new(),
                                    });
                                    if input.eligible() && from_rank <= 4 {
                                        cases.push(DecisionCase {
                                            input: Input {
                                                deferred: true,
                                                ..input
                                            },
                                            result: OnceLock::new(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        cases
    });
    &CASES
}

fn can_promote(choice: PromotionChoice) -> bool {
    choice != NoPromotion
}

fn check_single_choices(
    relation: &str,
    check: impl Fn(Input, MoveRules, PromotionChoice) -> Option<bool>,
) -> (usize, usize) {
    let mut inputs = 0;
    let mut checked = 0;
    for case in decision_cases() {
        let before = checked;
        for (rules, &choice) in promotion_rules().iter().zip(&case.decisions().choices) {
            if let Some(choice) = choice
                && let Some(ok) = check(case.input, rules.rules, choice)
            {
                assert!(
                    ok,
                    "{relation}: {:?}; input {:?}; output {choice:?}",
                    rules.codes, case.input
                );
                checked += 1;
            }
        }
        inputs += usize::from(before != checked);
    }
    println!("{relation}: inputs={inputs} checks={checked}");
    (inputs, checked)
}

fn check_choice_pairs(
    relation: &str,
    change: Change,
    include: impl Fn(Input) -> bool,
    check: impl Fn(Input, MoveRules, PromotionChoice, PromotionChoice) -> Option<bool>,
) -> (usize, usize) {
    let rules = promotion_rules();
    let mut pairs: Vec<_> = rule_pairs(change, rules)
        .map(|pair| (pair, false))
        .collect();
    let mut inputs = 0;
    let mut checked = 0;
    for case in decision_cases().iter().filter(|case| include(case.input)) {
        let before = checked;
        let choices = &case.decisions().choices;
        for &mut ((left, right), ref mut visited) in &mut pairs {
            if let (Some(a), Some(b)) = (choices[left], choices[right])
                && let Some(ok) = check(case.input, rules[left].rules, a, b)
            {
                assert!(
                    ok,
                    "{relation}: {:?} -> {:?}; input {:?}; outputs {a:?} -> {b:?}",
                    rules[left].codes, rules[right].codes, case.input
                );
                *visited = true;
                checked += 1;
            }
        }
        inputs += usize::from(before != checked);
    }
    let checked_pairs = pairs
        .into_iter()
        .filter(|&(_, visited)| visited)
        .map(|(pair, _)| pair_codes(rules, pair))
        .collect();
    assert_coverage(relation, &checked_pairs, &declared_pairs(&[change], true));
    println!("{relation}: inputs={inputs} comparisons={checked}");
    (inputs, checked)
}

#[test]
fn article_17_18_30_promotion_requires_an_eligible_piece_and_zone() {
    let (inputs, checks) = check_single_choices("P-A (decision)", |i, _, choice| {
        Some(!can_promote(choice) || i.eligible() && (i.from_rank <= 4 || i.to_rank <= 4))
    });
    assert_eq!((inputs, checks), (15_560, 717_408));
    let cases = decision_cases();
    let calls: usize = cases.iter().map(|case| case.decisions().calls).sum();
    assert_eq!((cases.len(), calls), (15_560, 717_408));
    println!("Promotion table: inputs={} calls={calls}", cases.len());
}

#[test]
fn article_18_30_forced_promotion_requires_a_last_rank_pawn_or_lance() {
    let actual = check_single_choices("P-B (decision)", |i, rules, choice| {
        Some(
            choice != PromotionForced
                || i.to_rank == 1
                    && i.eligible()
                    && (rules.p6 && matches!(i.kind, Pawn | Lance) || rules.p5 && i.kind == Pawn),
        )
    });
    assert_eq!(actual, (15_560, 717_408));
}

#[test]
fn article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between() {
    // 表 II/III。成香・成仲は成否の両版を比較する対照。
    for (relation, change, relief_kind, expected_pairs) in [
        ("P-C P3", Change::P3, Lance, 158_976),
        ("P-C P4", Change::P4, GoBetween, 159_024),
    ] {
        let actual = check_choice_pairs(
            relation,
            change,
            |i| i.eligible() || i.promoted && matches!(i.kind, WhiteHorse | DrunkElephant),
            |i, rules, base, with_relief| {
                let relief = i.eligible() && i.kind == relief_kind && i.is_quiet_last_rank();
                if relief && i.u3_excludes_relief(rules) {
                    return None;
                }
                Some(if i.promoted {
                    with_relief == base
                } else {
                    can_promote(with_relief) == (can_promote(base) || relief)
                        && (!relief || relief_kind != GoBetween || with_relief == PromotionOptional)
                })
            },
        );
        assert_eq!(actual, (7_240, expected_pairs));
    }
}

#[test]
fn article_30_p1_p2_extend_quiet_promotion_to_their_zones() {
    // 表 I の印のない、成れる種類の未成駒。
    for (relation, promotion) in [("P-D P1", P1), ("P-D P2", P2)] {
        let actual = check_choice_pairs(
            relation,
            Change::PromotionBase(P0, promotion),
            |i| i.eligible() && !i.deferred,
            |i, _, base, extended| {
                let from = i.from_rank <= 4;
                let to = i.to_rank <= 4;
                let zone = if promotion == P1 {
                    from && to
                } else {
                    from || to
                };
                Some(can_promote(extended) == (can_promote(base) || !i.capture && zone))
            },
        );
        assert_eq!(actual, (4_996, 79_936));
    }
}

#[test]
fn article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank() {
    // 表 I/IV の非歩兵。金将として表す成歩も含む。
    let non_pawn = check_choice_pairs(
        "P-E non-pawn",
        Change::P5,
        |i| i.kind != Pawn,
        |_, _, base, with_p5| Some(base == with_p5),
    );
    assert_eq!(non_pawn, (15_504, 357_440));

    // 表 V のうち P5 で保留の来歴が決まる歩兵だけ。印のない歩兵の来歴は U5。
    let pawn = check_single_choices("P-E deferred pawn", |i, rules, choice| {
        if i.kind != Pawn || !i.deferred || !rules.p5 || i.u4_excludes_pawn_choice(rules) {
            return None;
        }
        let expected = if i.to_rank == 1 && (i.capture || rules.promotion == P2) {
            PromotionForced
        } else {
            NoPromotion
        };
        assert_eq!(
            choice,
            expected,
            "P-E (deferred pawn): {:?}; input {i:?}",
            move_codes(rules)
        );
        Some(true)
    });
    assert_eq!(pawn, (12, 272));
}
