//! 条文で定めた成りの比較と、入力および規則の組の件数を確かめる。
use PieceKind::*;
use PromotionChoice::*;
use PromotionRule::*;
use minase_core::{Color, MoveRules, PieceKind, PromotionChoice, PromotionRule, Square};

use super::{all_rules, swap_square};

#[derive(Clone, Copy)]
enum Path {
    Vertical,
    Diagonal,
    Horizontal(u8),
}

// 第9〜12条の段差と、それぞれの代表の筋。盤上の動きや利きは計算しない。
type Band = (i8, i8, Path);
use Path::{Diagonal as D, Horizontal as H, Vertical as V};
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

fn eligible(kind: PieceKind, promoted: bool) -> bool {
    !promoted && !matches!(kind, King | FreeKing | Lion)
}

fn entry_rank(kind: PieceKind) -> i8 {
    match kind {
        Rook | DragonKing | VerticalMover | ReverseChariot | DragonHorse | Lance | Bishop => 1,
        Kirin | Phoenix => 3,
        _ => 4,
    }
}

#[derive(Clone, Copy, Debug)]
struct Input {
    color: Color,
    kind: PieceKind,
    promoted: bool,
    from_rank: i8,
    to_rank: i8,
    from: Square,
    to: Square,
    capture: bool,
    deferred: bool,
}

impl Input {
    fn appears(self, rules: MoveRules) -> bool {
        if !self.deferred {
            return true;
        }
        match rules.promotion {
            P0 => rules.p5 && self.kind == Pawn,
            P1 => true,
            P2 => self.from_rank >= entry_rank(self.kind) || (rules.p5 && self.kind == Pawn),
        }
    }

    fn assert_condition(
        self,
        ok: bool,
        stats: &mut Stats,
        key: usize,
        a: MoveRules,
        b: Option<MoveRules>,
        values: (PromotionChoice, Option<PromotionChoice>),
    ) {
        if !ok {
            stats.failures += 1;
            if stats.failures <= 20 {
                println!(
                    "PROM-DIFF\t{}\t{self:?}\t{a:?}\t{b:?}\t{values:?}",
                    [
                        "P-A", "P-B", "P-C3", "P-C4", "P-D1", "P-D2", "P-E-pair", "P-E-pawn"
                    ][key]
                );
            }
        }
    }
}

#[derive(Default)]
struct Stats {
    inputs: [usize; 8],
    comparisons: [usize; 8],
    all_inputs: usize,
    marked_nonpawns: usize,
    marked_pawns: usize,
    calls: usize,
    failures: usize,
}

fn compare(input: Input, rules: &[MoveRules], stats: &mut Stats) {
    let mut by_input = [0_usize; 8];
    stats.all_inputs += 1;
    if input.deferred {
        if input.kind == Pawn {
            stats.marked_pawns += 1;
        } else {
            stats.marked_nonpawns += 1;
        }
    }
    let choices: [_; 48] = std::array::from_fn(|index| {
        let s = rules[index];
        input.appears(s).then(|| {
            stats.calls += 1;
            s.promotion_choice_for(
                input.color,
                input.kind,
                input.promoted,
                input.from,
                input.to,
                input.capture,
                input.deferred,
            )
        })
    });
    let valid_piece = eligible(input.kind, input.promoted);
    let from_in = input.from_rank <= 4;
    let to_in = input.to_rank <= 4;
    let last = input.to_rank == 1;
    let can = |choice| choice != NoPromotion;
    for (index, &a) in rules.iter().enumerate() {
        let Some(choice) = choices[index] else {
            continue;
        };
        let mut assert = |key: usize, ok, other: Option<usize>| {
            by_input[key] += 1;
            input.assert_condition(
                ok,
                stats,
                key,
                a,
                other.map(|j| rules[j]),
                (choice, other.and_then(|j| choices[j])),
            );
        };
        assert(0, !can(choice) || valid_piece && (from_in || to_in), None);
        assert(
            1,
            choice != PromotionForced
                || last
                    && valid_piece
                    && (a.p6 && matches!(input.kind, Pawn | Lance) || a.p5 && input.kind == Pawn),
            None,
        );
        if valid_piece || input.promoted && matches!(input.kind, WhiteHorse | DrunkElephant) {
            for (bit, modifier, kind, key) in [(1, a.p3, Lance, 2), (2, a.p4, GoBetween, 3)] {
                if modifier {
                    continue;
                }
                let j = index + bit;
                let Some(other) = choices[j] else { continue };
                let relief = valid_piece && input.kind == kind && !input.capture && last;
                let u3 = relief && input.deferred && a.promotion == P2;
                if !u3 {
                    let optional_go_between = key != 3 || !relief || other == PromotionOptional;
                    let relation = if valid_piece {
                        can(other) == (can(choice) || relief)
                    } else {
                        other == choice
                    };
                    assert(key, relation && optional_go_between, Some(j));
                }
            }
        }
        if valid_piece && !input.deferred && a.promotion == P0 {
            for (delta, quiet_zone, key) in [(16, from_in && to_in, 4), (32, from_in || to_in, 5)] {
                let j = index + delta;
                assert(
                    key,
                    can(choices[j].unwrap()) == (can(choice) || !input.capture && quiet_zone),
                    Some(j),
                );
            }
        }
        if input.kind != Pawn && !a.p5 {
            let j = index + 4;
            if let Some(other) = choices[j] {
                assert(6, choice == other, Some(j));
            }
        }
        if input.kind == Pawn && input.deferred && a.p5 {
            let expected = if !last || !input.capture && a.promotion == P0 {
                Some(NoPromotion)
            } else if input.capture || a.promotion == P2 {
                Some(PromotionForced)
            } else {
                None // U4は、この組のP-Eの主張だけを外す。
            };
            if let Some(expected) = expected {
                assert(7, choice == expected, None);
            }
        }
    }
    for (index, count) in by_input.into_iter().enumerate() {
        stats.inputs[index] += usize::from(count != 0);
        stats.comparisons[index] += count;
    }
}

#[test]
fn phase0_promotion_domains() {
    let rules = all_rules();
    let rules = &rules[..48]; // 獅子の群はL0。
    let mut failures = 0;
    for color in [Color::Black, Color::White] {
        let mut stats = Stats::default();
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
                                let sq = Square::new(12 - file, (12 - rank) as u8).unwrap();
                                if color == Color::White {
                                    swap_square(sq)
                                } else {
                                    sq
                                }
                            };
                            let from = make(file_a, from_rank);
                            let to = make(file_b, to_rank);
                            for capture in [false, true] {
                                let i = Input {
                                    color,
                                    kind,
                                    promoted,
                                    from_rank,
                                    to_rank,
                                    from,
                                    to,
                                    capture,
                                    deferred: false,
                                };
                                compare(i, rules, &mut stats);
                                if eligible(kind, promoted) && from_rank <= 4 {
                                    compare(
                                        Input {
                                            deferred: true,
                                            ..i
                                        },
                                        rules,
                                        &mut stats,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        println!(
            "PROM\t{color:?}\tinputs {:?}\tassertions {:?}\tunion {}\tmarked_nonpawns {}\tmarked_pawns {}\tcalls {}\tfailures {}",
            stats.inputs,
            stats.comparisons,
            stats.all_inputs,
            stats.marked_nonpawns,
            stats.marked_pawns,
            stats.calls,
            stats.failures
        );
        failures += stats.failures;
    }
    assert_eq!(failures, 0, "see PROM-DIFF for discrepancies");
}
