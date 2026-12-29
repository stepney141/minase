use super::*;
use crate::Color;
use crate::promotion::PromotionChoice::{self, NoPromotion, PromotionForced, PromotionOptional};
use PieceKind::*;
use PromotionRule::{OneMoveRecovery, Standard, ZoneWithEntryDelay};
use witnesses::{
    COLORS, P_C, P_D, TB1, TB2, TB3, WP_A, WP_D_OUTSIDE, WP_E_GO, WP_E_MARK_EARLY, WP_E_MARK_QUIET,
    WP_E_MARK_TAKE, WP_F1, WP_F1_CONTROL, WP_LANCE_WAIT, WP_PROMOTED_GO, WP_PROMOTED_LANCE,
    WP_SILVER, WP1,
};

#[test]
fn article_17_18_two_stage_moves_never_promote() {
    // 標本と証人の D0/D2 で、すべての成る版に3条件を課す。
    let fixtures = [
        &WP_A,
        &WP_SILVER,
        &WP_PROMOTED_LANCE,
        &WP_PROMOTED_GO,
        &WP_D_OUTSIDE,
    ];
    let positions: Vec<_> = samples()
        .iter()
        .chain(witnesses::positions(&fixtures))
        .collect();
    assert!(!positions.is_empty(), "P-A (legal moves) has no positions");
    let mut checked = BTreeSet::new();
    let mut promoted = 0;
    for (index, case) in all_rules().iter().enumerate() {
        for &sample in &positions {
            let position = sample.position(index);
            for entry in sample.moves(index) {
                if !entry.versions.can_promote() {
                    continue;
                }
                let shape = entry.shape;
                if shape.mid.is_some()
                    || !eligible_piece(position, shape)
                    || (opponent_rank(position, shape.from) > 4
                        && opponent_rank(position, shape.to) > 4)
                {
                    move_failure(
                        "P-A: a promoted version needs an eligible piece, the zone and no intermediate square",
                        position,
                        &[case.codes],
                        ShapeDiff {
                            shape: entry.shape,
                            left: entry.versions,
                            right: entry.versions.difference(Versions::PROMOTED),
                        },
                    );
                }
                promoted += 1;
            }
        }
        checked.insert(case.codes);
    }
    assert_coverage("P-A", &checked, &declared_codes(false));
    assert!(promoted > 0, "P-A: no promoting moves checked");
    witnesses::assert_absolute_count("P-A", 3);
    println!(
        "P-A (legal moves): positions={} sets={} promoted_moves={promoted} changed_moves=0",
        positions.len(),
        checked.len()
    );
}

fn check_forced_last_rank_promotion(sample: &PositionMoves, pair: (usize, usize)) -> u32 {
    let left = sample.moves(pair.0);
    let right = sample.moves(pair.1);
    let position = sample.position(pair.0);
    let mut changed = 0;
    let (a, b) = pair_codes(all_rules(), pair);
    for (base, plus_forced_last_rank_promotion) in left.iter().zip(right) {
        if base.shape != plus_forced_last_rank_promotion.shape {
            let diff = if base.shape < plus_forced_last_rank_promotion.shape {
                ShapeDiff {
                    shape: base.shape,
                    left: base.versions,
                    right: Versions::NONE,
                }
            } else {
                ShapeDiff {
                    shape: plus_forced_last_rank_promotion.shape,
                    left: Versions::NONE,
                    right: plus_forced_last_rank_promotion.versions,
                }
            };
            move_failure(
                "P-B: forced-last-rank-promotion changed the set of shapes",
                position,
                &[a, b],
                diff,
            );
        }
        let expected = if base.versions == Versions::BOTH
            && opponent_rank(position, base.shape.to) == 1
            && matches!(
                position.piece_at(base.shape.from).unwrap().kind(),
                Some(Pawn | Lance)
            ) {
            Versions::PROMOTED
        } else {
            base.versions
        };
        if expected != plus_forced_last_rank_promotion.versions {
            move_failure(
                "P-B: forced-last-rank-promotion did not remove exactly the required unpromoted versions (expected vs. actual under forced-last-rank-promotion)",
                position,
                &[a, b],
                ShapeDiff {
                    shape: base.shape,
                    left: expected,
                    right: plus_forced_last_rank_promotion.versions,
                },
            );
        }
        changed += base
            .versions
            .changed_count(plus_forced_last_rank_promotion.versions);
    }
    if let Some(entry) = left.get(right.len()) {
        move_failure(
            "P-B: forced-last-rank-promotion removed a shape",
            position,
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
            "P-B: forced-last-rank-promotion added a shape",
            position,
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
fn article_18_30_forced_last_rank_promotion_removes_only_eligible_unpromoted_versions() {
    // D0/D2 の標本、WP1 と最奥段の対照。D1 の保留歩兵は使わない。
    witnesses::assert_absolute_count("P-B", 2);
    let extra = [&WP_F1, &WP_F1_CONTROL, &WP_LANCE_WAIT, &WP_SILVER];
    compare_position_pairs(
        "P-B (legal moves)",
        &[Change::ForcedLastRankPromotion],
        288,
        samples()
            .iter()
            .chain(witnesses::positions(WP1.iter().chain(&extra))),
        check_forced_last_rank_promotion,
    );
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
        let zone_with_entry_delay_entry_rank = match self.kind {
            Rook | DragonKing | VerticalMover | ReverseChariot | DragonHorse | Lance | Bishop => 1,
            Kirin | Phoenix => 3,
            _ => 4,
        };
        match rules.promotion {
            Standard => rules.deferred_pawn_last_rank_only && self.kind == Pawn,
            OneMoveRecovery => true,
            ZoneWithEntryDelay => {
                self.from_rank >= zone_with_entry_delay_entry_rank
                    || rules.deferred_pawn_last_rank_only && self.kind == Pawn
            }
        }
    }

    fn is_quiet_last_rank(self) -> bool {
        !self.capture && self.to_rank == 1
    }

    fn u3_excludes_relief(self, rules: MoveRules) -> bool {
        // U3 (P-C): 第19条第1項、第30条promotion:zone-with-entry-delay/lance-last-rank-rescue/go-between-last-rank-rescue。
        // docs/proposals/rulebook-readings.md「promotion:zone-with-entry-delayの待機と最奥段の救済の併用」。
        self.deferred && rules.promotion == ZoneWithEntryDelay && self.is_quiet_last_rank()
    }

    fn u4_excludes_pawn_choice(self, rules: MoveRules) -> bool {
        // U4 (P-E): 第18条第5項、第19条第1項、第30条promotion:one-move-recovery/deferred-pawn-last-rank-onlyと表末尾の注記。
        // 設計書「規則書が決めない場合」。保留歩兵の取らない最奥段の主張だけ除外。
        rules.promotion == OneMoveRecovery && self.is_quiet_last_rank()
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
    &all_rules()[..P_RULE_COUNT] // 獅子は Protected 固定。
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
                    && (rules.forced_last_rank_promotion && matches!(i.kind, Pawn | Lance)
                        || rules.deferred_pawn_last_rank_only && i.kind == Pawn),
        )
    });
    assert_eq!(actual, (15_560, 717_408));
}

#[test]
fn article_19_30_lance_last_rank_rescue_go_between_last_rank_rescue_grant_last_rank_relief_without_forcing_go_between()
 {
    // 表 II/III。成香・成仲は成否の両版を比較する対照。
    for (relation, change, relief_kind, expected_pairs) in [
        (
            "P-C lance-last-rank-rescue",
            Change::LanceLastRankRescue,
            Lance,
            158_976,
        ),
        (
            "P-C go-between-last-rank-rescue",
            Change::GoBetweenLastRankRescue,
            GoBetween,
            159_024,
        ),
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
fn article_30_one_move_recovery_zone_with_entry_delay_extend_quiet_promotion_to_their_zones() {
    // 表 I の印のない、成れる種類の未成駒。
    for (relation, promotion) in [
        ("P-D promotion:one-move-recovery", OneMoveRecovery),
        ("P-D promotion:zone-with-entry-delay", ZoneWithEntryDelay),
    ] {
        let actual = check_choice_pairs(
            relation,
            Change::PromotionBase(Standard, promotion),
            |i| i.eligible() && !i.deferred,
            |i, _, base, extended| {
                let from = i.from_rank <= 4;
                let to = i.to_rank <= 4;
                let zone = if promotion == OneMoveRecovery {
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
fn article_30_deferred_pawn_last_rank_only_changes_only_pawns_and_limits_deferred_promotion_to_last_rank()
 {
    // 表 I/IV の非歩兵。金将として表す成歩も含む。
    let non_pawn = check_choice_pairs(
        "P-E non-pawn",
        Change::DeferredPawnLastRankOnly,
        |i| i.kind != Pawn,
        |_, _, base, with_deferred_pawn_last_rank_only| {
            Some(base == with_deferred_pawn_last_rank_only)
        },
    );
    assert_eq!(non_pawn, (15_504, 357_440));

    // 表 V のうち deferred-pawn-last-rank-only で保留の来歴が決まる歩兵だけ。印のない歩兵の来歴は U5。
    let pawn = check_single_choices("P-E deferred pawn", |i, rules, choice| {
        if i.kind != Pawn
            || !i.deferred
            || !rules.deferred_pawn_last_rank_only
            || i.u4_excludes_pawn_choice(rules)
        {
            return None;
        }
        let expected = if i.to_rank == 1 && (i.capture || rules.promotion == ZoneWithEntryDelay) {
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

fn opponent_rank(position: &Position, square: Square) -> u8 {
    match position.side_to_move() {
        Color::Black => 12 - square.rank(),
        Color::White => 1 + square.rank(),
    }
}

fn eligible_piece(position: &Position, shape: Shape) -> bool {
    let piece = position.piece_at(shape.from).unwrap();
    !piece.is_promoted() && !matches!(piece.kind().unwrap(), King | FreeKing | Lion | CrownPrince)
}

fn is_quiet(position: &Position, shape: Shape) -> bool {
    position.captured_squares(shape.candidate()) == [None, None]
}

fn assert_promotion_versions(
    relation: &str,
    position: &Position,
    codes: &[Codes],
    shape: Shape,
    expected: Versions,
    actual: Versions,
) {
    if expected != actual {
        move_failure(
            relation,
            position,
            codes,
            ShapeDiff {
                shape,
                left: expected,
                right: actual,
            },
        );
    }
}

#[test]
fn article_19_30_last_rank_relief_reaches_both_colors() {
    // D0/D2。本番の成り判定を直接呼ばず、合法手の全体にある2版を比べる。
    // witnesses.md 54〜57、60〜65.
    assert_eq!(P_C.len(), 10, "P-C (legal moves): witness rows");
    let rules = all_rules();
    for (label, change, relief_kind) in [
        ("lance-last-rank-rescue", Change::LanceLastRankRescue, Lance),
        (
            "go-between-last-rank-rescue",
            Change::GoBetweenLastRankRescue,
            GoBetween,
        ),
    ] {
        let expected_pairs = declared_pairs(&[change], false);
        let mut changed = 0;
        let mut comparisons = 0;
        for &(fixture, text) in P_C {
            let without_u3;
            let expected = if relief_kind == Lance && std::ptr::eq(fixture, &WP_LANCE_WAIT) {
                // この D2 の promotion:zone-with-entry-delay だけが待機と救済の重なる U3。
                without_u3 = expected_pairs
                    .iter()
                    .copied()
                    .filter(|(left, _)| left.0 & bit(RuleOption::PromotionZoneWithEntryDelay) == 0)
                    .collect();
                &without_u3
            } else {
                &expected_pairs
            };
            for side in COLORS {
                let sample = fixture.at(side);
                let shape = Shape::from(witnesses::named_move(text, side));
                let mut checked = BTreeSet::new();
                for (base, modifier) in rule_pairs(change, rules) {
                    let index = rules[base].rules;
                    let position = sample.position(base);
                    let piece = position.piece_at(shape.from).unwrap();
                    let relief = !piece.is_promoted()
                        && piece.kind() == Some(relief_kind)
                        && is_quiet(position, shape)
                        && opponent_rank(position, shape.to) == 1;
                    if relief
                        && index.promotion == ZoneWithEntryDelay
                        && position.promotion_deferred().contains(shape.from)
                    {
                        continue; // U3: 第19条第1項、第30条ZoneWithEntryDelay/LanceLastRankRescue/GoBetweenLastRankRescue。成りの判定の層と同じ除外。
                    }
                    let before = versions_at(sample.moves(base), shape);
                    let after = versions_at(sample.moves(modifier), shape);
                    // 第18条第5項と第30条lance-last-rank-rescue/go-between-last-rank-rescue/forced-last-rank-promotion。救済対象外の着手は両版とも変わらない。
                    let expected_version = if !relief {
                        before
                    } else if relief_kind == Lance
                        && rules[modifier].rules.forced_last_rank_promotion
                    {
                        Versions::PROMOTED
                    } else {
                        Versions::BOTH
                    };
                    assert_promotion_versions(
                        "P-C: last-rank relief (expected vs. actual)",
                        sample.position(modifier),
                        &[rules[base].codes, rules[modifier].codes],
                        shape,
                        expected_version,
                        after,
                    );
                    changed += before.changed_count(after);
                    checked.insert(pair_codes(rules, (base, modifier)));
                }
                assert_coverage(
                    format_args!(
                        "P-C {label} (legal moves), {} {side:?} {shape}",
                        fixture.name
                    ),
                    &checked,
                    expected,
                );
                comparisons += checked.len();
            }
        }
        println!(
            "P-C {label} (legal moves): positions={} comparisons={comparisons} changed_moves={changed}",
            P_C.len() * COLORS.len()
        );
    }
    witnesses::assert_absolute_count("P-C", 10);
}

#[test]
fn article_30_recovered_zone_with_entry_delay_allows_quiet_zone_exit() {
    // D2。各準備手順により待機は終わっている。歩兵の deferred-pawn-last-rank-only 保留が残る組は別の主張。
    // witnesses.md 66〜69.
    assert_eq!(P_D.len(), 4, "P-D (legal moves): witness rows");
    let rules = all_rules();
    for base in [OneMoveRecovery, ZoneWithEntryDelay] {
        let change = Change::PromotionBase(Standard, base);
        let expected_pairs = declared_pairs(&[change], false);
        let without_deferred_pawn_last_rank_only = expected_pairs
            .iter()
            .copied()
            .filter(|(left, _)| left.0 & bit(RuleOption::DeferredPawnLastRankOnly) == 0)
            .collect();
        let mut changed = 0;
        let mut comparisons = 0;
        for &(fixture, text, pawn) in P_D {
            let expected = if pawn {
                &without_deferred_pawn_last_rank_only
            } else {
                &expected_pairs
            };
            for side in COLORS {
                let sample = fixture.at(side);
                let shape = Shape::from(witnesses::named_move(text, side));
                let mut checked = BTreeSet::new();
                for (standard, variant) in rule_pairs(change, rules) {
                    if pawn && rules[standard].rules.deferred_pawn_last_rank_only {
                        continue;
                    }
                    let position = sample.position(variant);
                    let from = opponent_rank(position, shape.from) <= 4;
                    let to = opponent_rank(position, shape.to) <= 4;
                    let extended = is_quiet(position, shape)
                        && if base == OneMoveRecovery {
                            from && to
                        } else {
                            from || to
                        };
                    let before = versions_at(sample.moves(standard), shape);
                    let after = versions_at(sample.moves(variant), shape);
                    assert_promotion_versions(
                        "P-D: quiet promotion in the wrong zone (expected vs. actual)",
                        position,
                        &[rules[standard].codes, rules[variant].codes],
                        shape,
                        // 最奥段に着かないので第18条第5項の不成を必ず残す。
                        if before.can_promote() || extended {
                            Versions::BOTH
                        } else {
                            Versions::PLAIN
                        },
                        after,
                    );
                    changed += before.changed_count(after);
                    checked.insert(pair_codes(rules, (standard, variant)));
                }
                assert_coverage(
                    format_args!(
                        "P-D {base:?} (legal moves), {} {side:?} {shape}",
                        fixture.name
                    ),
                    &checked,
                    expected,
                );
                comparisons += checked.len();
            }
        }
        println!(
            "P-D {base:?} (legal moves): position_move_rows={} comparisons={comparisons} changed_moves={changed}",
            P_D.len() * COLORS.len()
        );
    }
    witnesses::assert_absolute_count("P-D", 4);
}

#[test]
fn article_30_deferred_pawn_last_rank_only_preserves_waiting_non_pawn_and_limits_marked_pawn_moves()
{
    // 非歩兵には D2 のみを使用。名指しの待機中の仲人の捕獲も両版を確認する。
    compare_position_pairs(
        "P-E non-pawn (legal moves)",
        &[Change::DeferredPawnLastRankOnly],
        288,
        witnesses::positions(&[&WP_E_GO]),
        |sample, (base, deferred_pawn_last_rank_only)| {
            let position = sample.position(base);
            for diff in differences(
                sample.moves(base),
                sample.moves(deferred_pawn_last_rank_only),
            ) {
                if position.piece_at(diff.shape.from).unwrap().kind() != Some(Pawn) {
                    move_failure(
                        "P-E: deferred-pawn-last-rank-only changed a non-pawn move",
                        position,
                        &[
                            all_rules()[base].codes,
                            all_rules()[deferred_pawn_last_rank_only].codes,
                        ],
                        diff,
                    );
                }
            }
            0
        },
    );

    // 保留歩兵は D1 の印と D2 の入陣手順からだけ特定する (U5)。
    let pawns = [
        (&WP_E_MARK_EARLY, "6d6c", false),
        (&WP_E_MARK_QUIET, "6b6a", true),
        (&WP_E_MARK_TAKE, "6b6a", false),
        (&TB1, "6d6c", false),
        (&TB2, "6c6b", false),
        (&TB3, "6d6c", false),
    ];
    // witnesses.md 71〜76: 保留を置いた対照3行と、入陣から指した3行。
    assert_eq!(
        pawns.len(),
        6,
        "P-E deferred pawn (legal moves): witness rows"
    );
    let mut comparisons = 0;
    for (fixture, text, quiet_last) in pawns {
        let expected: BTreeSet<_> = declared_codes(false)
            .into_iter()
            .filter(|code| {
                code.0 & bit(RuleOption::DeferredPawnLastRankOnly) != 0
                    && !(quiet_last && code.0 & bit(RuleOption::PromotionOneMoveRecovery) != 0)
            })
            .collect();
        for side in COLORS {
            let sample = fixture.at(side);
            let shape = Shape::from(witnesses::named_move(text, side));
            let mut checked = BTreeSet::new();
            for (index, case) in all_rules()
                .iter()
                .enumerate()
                .filter(|(_, case)| case.rules.deferred_pawn_last_rank_only)
            {
                let position = sample.position(index);
                let quiet = is_quiet(position, shape);
                let last = opponent_rank(position, shape.to) == 1;
                if last && quiet && case.rules.promotion == OneMoveRecovery {
                    continue; // U4: 第18条第5項、第19条第1項、第30条OneMoveRecovery/DeferredPawnLastRankOnlyと表末尾の注記。
                }
                let expected_version =
                    if last && (!quiet || case.rules.promotion == ZoneWithEntryDelay) {
                        Versions::PROMOTED
                    } else {
                        Versions::PLAIN
                    };
                assert_promotion_versions(
                    "P-E: wrong versions for a deferred pawn (expected vs. actual)",
                    position,
                    &[case.codes],
                    shape,
                    expected_version,
                    versions_at(sample.moves(index), shape),
                );
                checked.insert(case.codes);
            }
            assert_coverage(
                format_args!(
                    "P-E deferred pawn (legal moves), {} {side:?} {shape}",
                    fixture.name
                ),
                &checked,
                &expected,
            );
            comparisons += checked.len();
        }
    }
    witnesses::assert_absolute_count("P-E", 4);
    println!(
        "P-E deferred pawn (legal moves): positions={} checks={comparisons} changed_moves=0",
        pawns.len() * COLORS.len()
    );
}
