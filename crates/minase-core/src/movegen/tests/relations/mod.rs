//! 規則オプションの差を、条文が定める組どうしの関係で検査する。
//!
//! 同じ局面の合法手を2つ以上の規則の組で生成し、集合の等式、包含、増減する着手の条件が条文に従うかを確かめる。
//! `MoveRules` の型が表せる576通りをすべて列挙し、関係ごとに条文が定める組を比べる。
//! 成りの関係は `promotion_choice_for` の出力と合法手の両方で、獅子の関係と規則の群の間の独立性は合法手の層で検査する。
//! 獅子の関係には、全生成ではなく名指しの着手の合法性を比べるものもある。
//!
//! 検査と入力表は次のファイルに分ける。
//!
//! - `frames.rs` は、規則の群を変えても保たれる合法手の性質を検査する。
//! - `lion.rs` は、獅子の捕獲を制限する規則の関係を検査する。
//! - `promotion.rs` は、成りの判定と、合法手に現れる成る版と成らない版を検査する。
//! - `witnesses.rs` は、証人局面と対照局面、その名指しの着手と期待を宣言する。
//! - `trajectories.rs` は、同じ着手の列を指した後の状態と、検査用の着手の各版の有無を比べる。
//!
//! 関係、証人局面と対照局面、着手の列の表は
//! `docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase0/` の
//! `relations.md`、`witnesses.md`、`trajectories.md` にそれぞれある。
//! 期待値は `docs/rules/chu-shogi.md` の条文から決める。
//! この方式を採った理由と退けた代案は `docs/adr/check-rule-code-differences-as-relations-between-rule-sets.md` にある。
//!
//! 関係の判定に使う情報は次に限る。
//!
//! - 着手の始点、経由升、到達升、および成否と、指定した升の駒の種類、色、および成否。
//! - 捕獲の段階（`Position::captured_squares`）、段、敵陣、升の距離と隣接、および歩兵と仲人の1升の利き。
//! - テスト自身が指した着手の列、先獅子の記録、および成り権の保留の印。
//! - 別の規則の組の合法手と、先獅子の記録や指定した駒とその印を除いた局面の合法手。
//! - 成りの判定の層では、`promotion_choice_for` に与える入力と、2つの規則の組での出力。
//! - 名指しの着手について `is_legal_move` が返す真偽と、`try_make_move` で指した結果。
//!
//! 足の有無、走り駒の利き、捕獲を仮定した盤面、および成りの可否はテストの側で計算しない。
//! `special_move_is_legal`、`lion_capturer_promoted_to_lion`、`attackers_to_by` は呼ばず、`promotion_choice_for` は `promotion.rs` だけが呼ぶ。
//! 本番の判定を写すと、本番と期待値の両方に同じ誤りが入り、比較で見つけられないためである。
//!
//! 先獅子の記録と、promotion:one-move-recoveryおよびpromotion:zone-with-entry-delayの待機は、着手を指して作る。
//! 着手の列は規則の組ごとに別の `Position` で指し進める。
//! deferred-pawn-last-rank-onlyを採らないpromotion:standardでは着手を適用しても保留の印を消さないので、局面を組の間で使い回すと別の組で付いた印が残る。
//!
//! 規則書が合法手の全体を決めていない入力では、決まらない主張だけを除外し、U1〜U6の名前、条番号、参照先を記す。
//! 除外を広げると入力を調べずに関係が成立したように見えるため、件数や非空の検査で入力の欠落を防ぐ。
//! L-G、L-Hと、合法手の層のP-C、P-D、P-Eの保留歩兵では、固定した証人の行数も `assert` で確かめる。
//! 差が出た着手の数には下限を設けない。
//! 関係ごとの件数は `cargo test -p minase-core --lib movegen::tests::relations -- --show-output` で表示する。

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
use crate::rules::{LionRule, MoveRules, PromotionRule, RuleOption, Rules};
use crate::test_util::{capture_test_positions, reflect_ranks_and_swap_colors};
use crate::{Move, MoveGenerator, PieceKind, Position, PositionBuilder, Square};

use LionRule::{Protected, ProtectedNonLion, UnconditionalNonLion};
const P_BASES: [PromotionRule; 3] = [
    PromotionRule::Standard,
    PromotionRule::OneMoveRecovery,
    PromotionRule::ZoneWithEntryDelay,
];
const P_RULE_COUNT: usize = 48;

// 第33条の規則オプション列を、正準順の集合として保持する。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Codes(u16);

impl fmt::Debug for Codes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(
                RuleOption::ALL
                    .into_iter()
                    .filter(is_move_code)
                    .filter(|&code| self.0 & bit(code) != 0),
            )
            .finish()
    }
}

const fn bit(code: RuleOption) -> u16 {
    1 << code as u8
}

fn is_move_code(code: &RuleOption) -> bool {
    *code as u8 <= RuleOption::ForcedLastRankPromotion as u8
}

fn move_codes(rules: MoveRules) -> Codes {
    Codes(
        (Rules {
            moves: rules,
            ..Rules::JCSA
        })
        .options()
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
        for lion in [Protected, ProtectedNonLion, UnconditionalNonLion] {
            for lm in 0..4 {
                for promotion in P_BASES {
                    for pm in 0..16 {
                        let rules = MoveRules {
                            lion,
                            kirin_promotion_recapture: lm & 1 != 0,
                            per_step_protection: lm & 2 != 0,
                            promotion,
                            lance_last_rank_rescue: pm & 1 != 0,
                            go_between_last_rank_rescue: pm & 2 != 0,
                            deferred_pawn_last_rank_only: pm & 4 != 0,
                            forced_last_rank_promotion: pm & 8 != 0,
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

fn promotion_code(base: PromotionRule) -> RuleOption {
    match base {
        PromotionRule::Standard => RuleOption::PromotionStandard,
        PromotionRule::OneMoveRecovery => RuleOption::PromotionOneMoveRecovery,
        PromotionRule::ZoneWithEntryDelay => RuleOption::PromotionZoneWithEntryDelay,
    }
}

#[derive(Clone, Copy)]
enum Change {
    LionBase(LionRule, LionRule),
    PromotionBase(PromotionRule, PromotionRule),
    KirinPromotionRecapture,
    PerStepProtection,
    LanceLastRankRescue,
    GoBetweenLastRankRescue,
    DeferredPawnLastRankOnly,
    ForcedLastRankPromotion,
}

impl Change {
    fn apply(self, mut rules: MoveRules) -> Option<MoveRules> {
        match self {
            Self::LionBase(from, to) if rules.lion == from => rules.lion = to,
            Self::PromotionBase(from, to) if rules.promotion == from => rules.promotion = to,
            Self::KirinPromotionRecapture if !rules.kirin_promotion_recapture => {
                rules.kirin_promotion_recapture = true
            }
            Self::PerStepProtection if !rules.per_step_protection => {
                rules.per_step_protection = true
            }
            Self::LanceLastRankRescue if !rules.lance_last_rank_rescue => {
                rules.lance_last_rank_rescue = true
            }
            Self::GoBetweenLastRankRescue if !rules.go_between_last_rank_rescue => {
                rules.go_between_last_rank_rescue = true
            }
            Self::DeferredPawnLastRankOnly if !rules.deferred_pawn_last_rank_only => {
                rules.deferred_pawn_last_rank_only = true
            }
            Self::ForcedLastRankPromotion if !rules.forced_last_rank_promotion => {
                rules.forced_last_rank_promotion = true
            }
            _ => return None,
        }
        Some(rules)
    }

    fn code_delta(self) -> (u16, u16) {
        let lion_base = |base| match base {
            Protected => bit(RuleOption::LionCounterProtected),
            ProtectedNonLion => bit(RuleOption::LionCounterProtectedNonLion),
            UnconditionalNonLion => bit(RuleOption::LionCounterUnconditionalNonLion),
        };
        let (before, after) = match self {
            Self::LionBase(from, to) => (lion_base(from), lion_base(to)),
            Self::PromotionBase(from, to) => (bit(promotion_code(from)), bit(promotion_code(to))),
            Self::KirinPromotionRecapture => (0, bit(RuleOption::KirinPromotionRecapture)),
            Self::PerStepProtection => (0, bit(RuleOption::PerStepProtection)),
            Self::LanceLastRankRescue => (0, bit(RuleOption::LanceLastRankRescue)),
            Self::GoBetweenLastRankRescue => (0, bit(RuleOption::GoBetweenLastRankRescue)),
            Self::DeferredPawnLastRankOnly => (0, bit(RuleOption::DeferredPawnLastRankOnly)),
            Self::ForcedLastRankPromotion => (0, bit(RuleOption::ForcedLastRankPromotion)),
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
        bit(RuleOption::LionCounterProtected),
        bit(RuleOption::LionCounterProtectedNonLion),
        bit(RuleOption::LionCounterUnconditionalNonLion),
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
            for p in [
                RuleOption::PromotionStandard,
                RuleOption::PromotionOneMoveRecovery,
                RuleOption::PromotionZoneWithEntryDelay,
            ] {
                for pm in 0..16 {
                    codes.insert(Codes(
                        l | (lm * bit(RuleOption::KirinPromotionRecapture))
                            | bit(p)
                            | (pm * bit(RuleOption::LanceLastRankRescue)),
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

// U1 (L-H): 第15条第8〜10項、第16条第1・7・11項。第1段階の獅子自体が lion-counter:protected で
// 先獅子に守られるときの付け喰いだけを除外。docs/proposals/rulebook-readings.md「付け喰いの優先が及ぶ範囲」。
// U2 (L-G): 第13条第9項、第15条第9項、第16条第8〜10・13項、第29条per-step-protection。
// 非獅子の2段階着手と記録ありの隣接獅子の足の断定を除外。設計書「規則書が決めない場合」。
// U5 (P-E): 第18条第1項、第30条deferred-pawn-last-rank-only。D0の印なし歩兵の入陣履歴を仮定しない。
// 設計書「局面の供給」「規則書が決めない場合」。
// U6 (T-C): 第2条第4項、第19条、第30条promotion:one-move-recovery/lance-last-rank-rescue/go-between-last-rank-rescue。promotion:one-move-recovery待機中に取らない救済を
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
                            "D2 sample {seed:#x} ply {ply} lion-counter:protected+promotion:standard: {err}; SFEN {}",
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
