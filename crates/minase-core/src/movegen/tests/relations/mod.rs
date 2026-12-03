//! 規則コードの差を、条文が定める組どうしの関係で検査する。

mod frames;
mod lion;
mod promotion;
mod trajectories;
mod witnesses;

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::num::NonZeroU64;
use std::sync::{LazyLock, OnceLock};

use crate::notation::sfen::{SetupPosition, square_to_text, to_extended_sfen};
use crate::rng::XorShift64;
use crate::rules::{LionRule, MoveRules, PromotionRule, RuleCode, Rules};
use crate::test_util::{capture_test_positions, reflect_ranks_and_swap_colors};
use crate::{Move, MoveGenerator, PieceKind, Position, PositionBuilder, Square};

const L0: LionRule = LionRule::L0 { l4: false };
const L4: LionRule = LionRule::L0 { l4: true };
const L1: LionRule = LionRule::L1;
const P_BASES: [PromotionRule; 3] = [PromotionRule::P0, PromotionRule::P1, PromotionRule::P2];
const P_RULE_COUNT: usize = 48;

// 第33条の規則コード列を、正準順の集合として保持する。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Codes(u16);

impl fmt::Debug for Codes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(
                RuleCode::ALL
                    .into_iter()
                    .filter(is_move_code)
                    .filter(|&code| self.0 & bit(code) != 0),
            )
            .finish()
    }
}

const fn bit(code: RuleCode) -> u16 {
    1 << code as u8
}

fn is_move_code(code: &RuleCode) -> bool {
    *code as u8 <= RuleCode::P6 as u8
}

fn move_codes(rules: MoveRules) -> Codes {
    Codes(
        Vec::<RuleCode>::from(Rules {
            moves: rules,
            ..Rules::JCSA
        })
        .into_iter()
        .filter(is_move_code)
        .fold(0, |bits, code| bits | bit(code)),
    )
}

struct RuleCase {
    rules: MoveRules,
    codes: Codes,
}

fn all_rules() -> &'static [RuleCase] {
    static RULES: LazyLock<Vec<RuleCase>> = LazyLock::new(|| {
        let mut all = Vec::with_capacity(576);
        for lion in [L0, L4, L1] {
            for lm in 0..4 {
                for promotion in P_BASES {
                    for pm in 0..16 {
                        let rules = MoveRules {
                            lion,
                            l2: lm & 1 != 0,
                            l3: lm & 2 != 0,
                            promotion,
                            p3: pm & 1 != 0,
                            p4: pm & 2 != 0,
                            p5: pm & 4 != 0,
                            p6: pm & 8 != 0,
                        };
                        all.push(RuleCase {
                            rules,
                            codes: move_codes(rules),
                        });
                    }
                }
            }
        }
        all
    });
    &RULES
}

fn rule_indices() -> &'static HashMap<MoveRules, usize> {
    static INDICES: LazyLock<HashMap<MoveRules, usize>> = LazyLock::new(|| {
        all_rules()
            .iter()
            .enumerate()
            .map(|(i, case)| (case.rules, i))
            .collect()
    });
    &INDICES
}

fn promotion_code(base: PromotionRule) -> RuleCode {
    match base {
        PromotionRule::P0 => RuleCode::P0,
        PromotionRule::P1 => RuleCode::P1,
        PromotionRule::P2 => RuleCode::P2,
    }
}

#[derive(Clone, Copy)]
enum Change {
    LionBase(LionRule, LionRule),
    PromotionBase(PromotionRule, PromotionRule),
    L2,
    L3,
    P3,
    P4,
    P5,
    P6,
}

impl Change {
    fn apply(self, mut rules: MoveRules) -> Option<MoveRules> {
        match self {
            Self::LionBase(from, to) if rules.lion == from => rules.lion = to,
            Self::PromotionBase(from, to) if rules.promotion == from => rules.promotion = to,
            Self::L2 if !rules.l2 => rules.l2 = true,
            Self::L3 if !rules.l3 => rules.l3 = true,
            Self::P3 if !rules.p3 => rules.p3 = true,
            Self::P4 if !rules.p4 => rules.p4 = true,
            Self::P5 if !rules.p5 => rules.p5 = true,
            Self::P6 if !rules.p6 => rules.p6 = true,
            _ => return None,
        }
        Some(rules)
    }

    fn code_delta(self) -> (u16, u16) {
        let lion_base = |base| match base {
            L0 => bit(RuleCode::L0),
            L4 => bit(RuleCode::L0) | bit(RuleCode::L4),
            L1 => bit(RuleCode::L1),
        };
        let (before, after) = match self {
            Self::LionBase(from, to) => (lion_base(from), lion_base(to)),
            Self::PromotionBase(from, to) => (bit(promotion_code(from)), bit(promotion_code(to))),
            Self::L2 => (0, bit(RuleCode::L2)),
            Self::L3 => (0, bit(RuleCode::L3)),
            Self::P3 => (0, bit(RuleCode::P3)),
            Self::P4 => (0, bit(RuleCode::P4)),
            Self::P5 => (0, bit(RuleCode::P5)),
            Self::P6 => (0, bit(RuleCode::P6)),
        };
        (before & !after, after & !before)
    }
}

fn rule_pairs(change: Change, rules: &[RuleCase]) -> impl Iterator<Item = (usize, usize)> + '_ {
    rules.iter().enumerate().filter_map(move |(left, case)| {
        change
            .apply(case.rules)
            .map(|right| (left, rule_indices()[&right]))
    })
}

fn pair_codes(rules: &[RuleCase], (left, right): (usize, usize)) -> (Codes, Codes) {
    (rules[left].codes, rules[right].codes)
}

// relations.md「比べる規則の組」の直積。実際の MoveRules の列や対は使わない。
fn declared_codes(promotion_only: bool) -> BTreeSet<Codes> {
    const L_BASES: [u16; 3] = [
        bit(RuleCode::L0),
        bit(RuleCode::L0) | bit(RuleCode::L4),
        bit(RuleCode::L1),
    ];
    let l_bases = if promotion_only {
        &L_BASES[..1]
    } else {
        &L_BASES[..]
    };
    let l_modifiers = if promotion_only { 0..1 } else { 0..4 };
    let mut codes = BTreeSet::new();
    for &l in l_bases {
        for lm in l_modifiers.clone() {
            for p in [RuleCode::P0, RuleCode::P1, RuleCode::P2] {
                for pm in 0..16 {
                    codes.insert(Codes(
                        l | (lm * bit(RuleCode::L2)) | bit(p) | (pm * bit(RuleCode::P3)),
                    ));
                }
            }
        }
    }
    codes
}

fn declared_pairs(changes: &[Change], promotion_only: bool) -> BTreeSet<(Codes, Codes)> {
    let declared = declared_codes(promotion_only);
    let mut pairs = BTreeSet::new();
    for &change in changes {
        let (removed, added) = change.code_delta();
        for &before in &declared {
            if before.0 & removed == removed && before.0 & added == 0 {
                let after = Codes((before.0 & !removed) | added);
                if declared.contains(&after) {
                    pairs.insert((before, after));
                }
            }
        }
    }
    pairs
}

fn assert_coverage<T: fmt::Debug + Ord>(
    relation: impl fmt::Display,
    actual: &BTreeSet<T>,
    expected: &BTreeSet<T>,
) {
    assert!(
        actual == expected,
        "{relation} coverage: missing {:?}, unexpected {:?}",
        expected.difference(actual).collect::<Vec<_>>(),
        actual.difference(expected).collect::<Vec<_>>()
    );
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    from: Square,
    mid: Option<Square>,
    to: Square,
}

impl From<Move> for Shape {
    fn from(mv: Move) -> Self {
        Self {
            from: mv.from,
            mid: mv.mid,
            to: mv.to,
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", square_to_text(self.from))?;
        if let Some(mid) = self.mid {
            write!(f, "{}", square_to_text(mid))?;
        }
        write!(f, "{}", square_to_text(self.to))
    }
}

impl Shape {
    fn candidate(self) -> Move {
        Move {
            from: self.from,
            mid: self.mid,
            to: self.to,
            promote: false,
        }
    }

    fn lion_captures(self, position: &Position) -> impl Iterator<Item = Square> {
        position
            .captured_squares(self.candidate())
            .into_iter()
            .flatten()
            .filter(|&square| position.piece_at(square).unwrap().kind() == Some(PieceKind::Lion))
    }

    fn takes_lion(self, position: &Position) -> bool {
        self.lion_captures(position).next().is_some()
    }

    fn is_lion_move(self, position: &Position) -> bool {
        position.piece_at(self.from).unwrap().kind() == Some(PieceKind::Lion)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Versions(u8);

impl Versions {
    const NONE: Self = Self(0);
    const PLAIN: Self = Self(1);
    const PROMOTED: Self = Self(2);
    const BOTH: Self = Self(3);

    fn can_promote(self) -> bool {
        self.0 & Self::PROMOTED.0 != 0
    }

    fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    fn changed_count(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct NormalMove {
    shape: Shape,
    versions: Versions,
}

type NormalMoves = [NormalMove];

fn normalize(position: &Position, rules: MoveRules) -> Box<NormalMoves> {
    let mut moves = Vec::new();
    MoveGenerator::new(rules).generate_moves(position, &mut moves);
    moves.sort_unstable_by_key(|&mv| Shape::from(mv));
    moves
        .chunk_by(|a, b| Shape::from(*a) == Shape::from(*b))
        .map(|group| {
            let shape = Shape::from(group[0]);
            let versions = Versions(group.iter().fold(0, |bits, mv| {
                bits | if mv.promote {
                    Versions::PROMOTED.0
                } else {
                    Versions::PLAIN.0
                }
            }));
            NormalMove { shape, versions }
        })
        .collect()
}

fn versions_at(moves: &NormalMoves, shape: Shape) -> Versions {
    moves
        .binary_search_by_key(&shape, |entry| entry.shape)
        .map_or(Versions::NONE, |index| moves[index].versions)
}

struct ShapeDiff {
    shape: Shape,
    left: Versions,
    right: Versions,
}

fn differences<'a>(
    mut left: &'a NormalMoves,
    mut right: &'a NormalMoves,
) -> impl Iterator<Item = ShapeDiff> + 'a {
    use std::cmp::Ordering;

    if left == right {
        left = &[];
        right = &[];
    }
    std::iter::from_fn(move || {
        loop {
            let a = left.first();
            let b = right.first();
            let order = match (a, b) {
                (Some(a), Some(b)) => a.shape.cmp(&b.shape),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => return None,
            };
            let a = a.filter(|_| order != Ordering::Greater);
            let b = b.filter(|_| order != Ordering::Less);
            if a.is_some() {
                left = &left[1..];
            }
            if b.is_some() {
                right = &right[1..];
            }
            let left = a.map_or(Versions::NONE, |entry| entry.versions);
            let right = b.map_or(Versions::NONE, |entry| entry.versions);
            if left != right {
                return Some(ShapeDiff {
                    shape: a.or(b).unwrap().shape,
                    left,
                    right,
                });
            }
        }
    })
}

fn extended_sfen(position: &Position) -> String {
    to_extended_sfen(
        &SetupPosition::new(position.clone(), position.lion_capture_square(), 1).unwrap(),
    )
}

fn displayed_moves(shape: Shape, versions: Versions) -> Vec<String> {
    let mut moves = Vec::with_capacity(2);
    if versions.0 & Versions::PLAIN.0 != 0 {
        moves.push(shape.to_string());
    }
    if versions.can_promote() {
        moves.push(format!("{shape}+"));
    }
    moves
}

struct MoveSequence<'a>(&'a [Move]);

impl fmt::Display for MoveSequence<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, &mv) in self.0.iter().enumerate() {
            if index != 0 {
                f.write_str(" ")?;
            }
            write!(f, "{}", Shape::from(mv))?;
            if mv.promote {
                f.write_str("+")?;
            }
        }
        Ok(())
    }
}

#[cold]
#[track_caller]
fn move_failure(relation: &str, position: &Position, codes: &[Codes], diff: ShapeDiff) -> ! {
    panic!(
        "{relation}: {codes:?}\nSFEN {}\nonly on left: {:?}; only on right: {:?}",
        extended_sfen(position),
        displayed_moves(diff.shape, diff.left.difference(diff.right)),
        displayed_moves(diff.shape, diff.right.difference(diff.left))
    );
}

fn without_record(position: &Position) -> Position {
    let mut cleared = position.clone();
    cleared.set_lion_capture(None).unwrap();
    cleared
}

// p⊖x: x の印も取り除くが、先獅子の記録は消さない。
fn without_piece(position: &Position, removed: Square) -> Position {
    let mut builder = PositionBuilder::new(position.side_to_move());
    for square in Square::all().filter(|&square| square != removed) {
        if let Some(piece) = position.piece_at(square) {
            builder.put(square, piece).unwrap();
            if position.promotion_deferred().contains(square) {
                builder.mark_promotion_deferred(square).unwrap();
            }
        }
    }
    let mut rebuilt = builder.finish().unwrap();
    rebuilt
        .set_lion_capture(position.lion_capture_square())
        .unwrap();
    rebuilt
}

// U1 (L-H): 第15条第8〜10項、第16条第1・7・11項。第1段階の獅子自体が L0 で
// 先獅子に守られるときの付け喰いだけを除外。docs/proposals/rulebook-readings.md「付け喰いの優先が及ぶ範囲」。
// U2 (L-G): 第13条第9項、第15条第9項、第16条第8〜10・13項、第29条L3。
// 非獅子の2段階着手と記録ありの隣接獅子の足の断定を除外。設計書「規則書が決めない場合」。
// U5 (P-E): 第18条第1項、第30条P5。D0の印なし歩兵の入陣履歴を仮定しない。
// 設計書「局面の供給」「規則書が決めない場合」。
// U6 (T-C): 第2条第4項、第19条、第30条P1/P3/P4。P1待機中に取らない救済を
// 断った後の待機の再開は断定しない。設計書「規則書が決めない場合」。

type MoveCache = Box<[OnceLock<Box<NormalMoves>>]>;

struct Preparation {
    name: &'static str,
    steps: Box<[Move]>,
    record: Option<Square>,
    positions: Box<[OnceLock<Position>]>,
}

struct PositionMoves {
    start: Position,
    preparation: Option<Preparation>,
    original: MoveCache,
    cleared: Option<MoveCache>,
}

impl PositionMoves {
    fn new(position: Position) -> Self {
        let has_record = position.lion_capture_square().is_some();
        Self::with_preparation(position, None, has_record)
    }

    fn with_prefix(
        start: Position,
        name: &'static str,
        steps: Box<[Move]>,
        record: Option<Square>,
    ) -> Self {
        if steps.is_empty() {
            return Self::new(start);
        }
        let preparation = Preparation {
            name,
            steps,
            record,
            positions: (0..all_rules().len()).map(|_| OnceLock::new()).collect(),
        };
        Self::with_preparation(start, Some(preparation), record.is_some())
    }

    fn with_preparation(
        start: Position,
        preparation: Option<Preparation>,
        has_record: bool,
    ) -> Self {
        let slots = || (0..all_rules().len()).map(|_| OnceLock::new()).collect();
        Self {
            start,
            preparation,
            original: slots(),
            cleared: has_record.then(slots),
        }
    }

    fn position(&self, rule: usize) -> &Position {
        let Some(prep) = &self.preparation else {
            return &self.start;
        };
        prep.positions[rule].get_or_init(|| {
            let case = &all_rules()[rule];
            let generator = MoveGenerator::new(case.rules);
            let mut position = self.start.clone();
            for ply in 0..prep.steps.len() {
                apply_preparation(
                    &mut position,
                    &prep.steps[..=ply],
                    &generator,
                    prep.name,
                    ply,
                );
            }
            assert_eq!(
                position.lion_capture_square(),
                prep.record,
                "{} {:?}: wrong record after {}; SFEN {}",
                prep.name,
                case.codes,
                MoveSequence(&prep.steps),
                extended_sfen(&position)
            );
            position
        })
    }

    #[cold]
    #[track_caller]
    fn fail_at(
        &self,
        relation: &str,
        rule: usize,
        clear: bool,
        codes: &[Codes],
        diff: ShapeDiff,
    ) -> ! {
        let position = self.position(rule);
        if clear && position.lion_capture_square().is_some() {
            move_failure(relation, &without_record(position), codes, diff);
        }
        move_failure(relation, position, codes, diff);
    }

    fn moves(&self, rule: usize) -> &NormalMoves {
        self.original[rule].get_or_init(|| normalize(self.position(rule), all_rules()[rule].rules))
    }

    fn moves_without_record(&self, rule: usize) -> &NormalMoves {
        match &self.cleared {
            Some(slots) => slots[rule].get_or_init(|| {
                normalize(
                    &without_record(self.position(rule)),
                    all_rules()[rule].rules,
                )
            }),
            None => self.moves(rule),
        }
    }

    fn moves_at(&self, rule: usize, clear: bool) -> &NormalMoves {
        if clear {
            self.moves_without_record(rule)
        } else {
            self.moves(rule)
        }
    }
}

fn apply_preparation(
    position: &mut Position,
    steps: &[Move],
    generator: &MoveGenerator,
    name: &str,
    ply: usize,
) {
    if let Err(err) = position.try_make_move(*steps.last().unwrap(), generator) {
        panic!(
            "{name} {:?}: move at ply {} rejected ({err}); moves: {}; SFEN {}",
            move_codes(generator.rules()),
            ply + 1,
            MoveSequence(steps),
            extended_sfen(position)
        );
    }
}

fn swap_square(square: Square) -> Square {
    Square::new(square.file(), 11 - square.rank()).unwrap()
}

fn swap_move(mv: Move) -> Move {
    Move {
        from: swap_square(mv.from),
        mid: mv.mid.map(swap_square),
        to: swap_square(mv.to),
        promote: mv.promote,
    }
}

fn samples() -> &'static [PositionMoves] {
    static SAMPLES: LazyLock<Vec<PositionMoves>> = LazyLock::new(|| {
        let mut original = capture_test_positions();
        assert_eq!(original.len(), 57);
        let mut reflected = Vec::with_capacity(original.len());
        let (d0, random) = original.split_at_mut(25);
        for position in &mut *d0 {
            *position = crate::parse_sfen(&crate::to_sfen(position)).unwrap();
        }
        reflected.extend(d0.iter().map(reflect_ranks_and_swap_colors));

        // D2: 抽選を反転盤でやり直さず、capture_test_positions と同じ先手版の
        // 着手列を再現し、反転した着手を反転した初期局面から指し直す。
        let generator = MoveGenerator::standard();
        let mut moves = Vec::new();
        let mut source_samples = random.iter();
        for seed in [0x5345_452d_4154_4b31, 0x5345_452d_4154_4b32] {
            let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
            let mut source = Position::initial();
            let mut swapped = reflect_ranks_and_swap_colors(&source);
            for ply in 0..=60 {
                if ply % 4 == 0 {
                    assert_eq!(
                        source_samples.next(),
                        Some(&source),
                        "sample at ply {ply} with seed {seed:#x}"
                    );
                    reflected.push(swapped.clone());
                }
                if ply == 60 {
                    break;
                }
                moves.clear();
                generator.generate_moves(&source, &mut moves);
                let mv = moves[rng.next() as usize % moves.len()];
                source.make_move_unchecked(mv, MoveRules::standard());
                swapped
                    .try_make_move(swap_move(mv), &generator)
                    .unwrap_or_else(|err| {
                        panic!(
                            "D2 sample {seed:#x} ply {ply} L0,P0: {err}; SFEN {}",
                            extended_sfen(&swapped)
                        );
                    });
            }
        }
        assert!(source_samples.next().is_none());
        original
            .into_iter()
            .chain(reflected)
            .chain(witnesses::sampled_positions())
            .map(PositionMoves::new)
            .collect()
    });
    &SAMPLES
}

fn compare_position_pairs<T: Copy>(
    relation: &str,
    changes: &[Change],
    expected_count: usize,
    positions: impl IntoIterator<Item = T>,
    compare: impl Fn(T, (usize, usize)) -> u32,
) {
    let positions: Vec<_> = positions.into_iter().collect();
    assert!(!positions.is_empty(), "{relation} has no positions");
    let rules = all_rules();
    let mut checked = BTreeSet::new();
    let mut differences = 0;
    for &change in changes {
        for pair in rule_pairs(change, rules) {
            differences += positions
                .iter()
                .map(|&position| u64::from(compare(position, pair)))
                .sum::<u64>();
            checked.insert(pair_codes(rules, pair));
        }
    }
    assert_coverage(relation, &checked, &declared_pairs(changes, false));
    assert_eq!(checked.len(), expected_count, "{relation} pair count");
    println!(
        "{relation}: positions={} pairs={} changed_moves={differences}",
        positions.len(),
        checked.len()
    );
}
