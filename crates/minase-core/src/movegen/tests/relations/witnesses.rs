//! フェーズ0の witnesses.md の証人と対照。各入力は先手版を宣言する。

use super::*;
use crate::Color;
use crate::notation::sfen::parse_extended_sfen;

pub(super) struct Fixture {
    pub(super) name: &'static str,
    sfen: &'static str,
    prefix: &'static str,
    record: Option<&'static str>,
    mark: Option<&'static str>,
    sides: [OnceLock<PositionMoves>; 2],
}

impl Fixture {
    pub(super) fn start(&self, side: Color) -> Position {
        let (sfen, _) = self.sfen.rsplit_once(' ').unwrap();
        let start = parse_extended_sfen(sfen, MoveRules::standard())
            .unwrap()
            .restore_position()
            .unwrap();
        if side == Color::White {
            reflect_ranks_and_swap_colors(&start)
        } else {
            start
        }
    }

    pub(super) fn steps(&self, side: Color) -> Box<[Move]> {
        self.prefix
            .split_whitespace()
            .map(|text| named_move(text, side))
            .collect()
    }

    pub(super) fn at(&self, side: Color) -> &PositionMoves {
        let reflected = side == Color::White;
        self.sides[usize::from(reflected)].get_or_init(|| {
            let start = self.start(side);
            let start = if let Some(mark) = self.mark {
                // D1: 入陣時に不成を選んだ歩兵の印だけを置く。
                let mut builder = PositionBuilder::new(start.side_to_move());
                for square in Square::all() {
                    if let Some(piece) = start.piece_at(square) {
                        builder.put(square, piece).unwrap();
                    }
                }
                builder.mark_promotion_deferred(square(mark, side)).unwrap();
                builder.finish().unwrap()
            } else {
                start
            };
            PositionMoves::with_prefix(
                start,
                self.name,
                self.steps(side),
                self.record.map(|text| square(text, side)),
            )
        })
    }
}

// D0 は盤と手番のみ、D2 は準備手つき、D1 は末尾欄に保留歩兵の升を持つ。
macro_rules! fixtures {
    ($($id:ident: $name:literal, $sfen:literal, $prefix:literal, $record:expr, $mark:expr;)*) => {
        $(pub(super) static $id: Fixture = Fixture {
            name: $name,
            sfen: $sfen,
            prefix: $prefix,
            record: $record,
            mark: $mark,
            sides: [const { OnceLock::new() }; 2],
        };)*
    };
}

fixtures! {
    WL1_DEST: "WL1-dest", "k11/12/10r1/12/6p5/6n3N1/6N5/3n3R4/3+H+D7/12/12/K11 w - 1 -", "2c2f", Some("2f"), None;
    WL1_MID: "WL1-mid", "k11/12/12/12/6p3+h1/6n3N1/6N5/3n3R4/3+H+D7/12/12/K11 w - 1 -", "2e2f2g", Some("2f"), None;
    WL1_IGUI: "WL1-igui", "k11/12/12/12/6p3+h1/6n3N1/6N5/3n3R4/3+H+D7/12/12/K11 w - 1 -", "2e2f2e", Some("2f"), None;
    WL1_DOUBLE: "WL1-double", "k11/12/12/12/6p3+h1/6n3N1/10+O1/3n3R4/3+H+D7/12/12/K11 w - 1 -", "2e2f2g", Some("2g"), None;
    WL1_FAR: "WL1-far", "k11/12/10r1/12/6p5/6n3N1/12/3n2NR4/3+H+D7/12/12/K11 w - 1 -", "2c2f", Some("2f"), None;
    WL2_NEW: "WL2-new", "k11/12/12/12/12/12/12/12/3p2po4/1R1n2N5/7G4/K5+O5 w - 1 -", "5i6j+", Some("6j"), None;
    WL2_KIRIN_PLAIN: "WL2-kirin-plain", "k11/12/12/12/12/12/12/12/3p2po4/1R1n2N5/7G4/K5+O5 w - 1 -", "5i6j", Some("6j"), None;
    WL2_NONKIRIN: "WL2-nonkirin", "k11/12/12/12/12/12/12/12/3p2ps4/1R1n2N5/7G4/K5+O5 w - 1 -", "5i6j+", Some("6j"), None;
    WL3_SOLE: "WL3-sole", "k11/12/12/12/12/6n5/6i5/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WL3_SOLE_RECORD: "WL3-sole-record", "k11/10r1/12/12/10+O1/6n5/6i5/6N5/12/12/12/K11 w - 1 -", "2b2e", Some("2e"), None;
    WL3_PAWN_OFFLINE: "WL3-pawn-offline", "k11/12/12/12/12/6N5/7p4/7n4/12/12/12/K11 b - 1 -", "", None, None;
    WL3_NOT_FOOT: "WL3-not-foot", "k11/12/12/12/12/6n5/6p5/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WL3_OTHER_FOOT: "WL3-other-foot", "k11/12/12/12/6p5/6n5/6i5/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WL3_SLIDER: "WL3-slider", "k11/12/12/12/12/6n5/7p4/6N5/9b2/12/12/K11 b - 1 -", "", None, None;
    WL3_VALUE: "WL3-value", "k11/12/12/12/6i5/6n5/7s4/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WL3_VALUE_PAWN: "WL3-value-pawn", "k11/12/12/12/6i5/6n5/7p4/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WL3_VALUE_RECORD: "WL3-value-record", "k11/12/10r1/12/6i5/6n3+O1/7s4/6N5/12/12/12/K11 w - 1 -", "2c2f", Some("2f"), None;
    WL3_VALUE_STRAIGHT: "WL3-value-straight", "k11/12/12/12/6i5/6n5/6s5/6N5/12/12/12/K11 b - 1 -", "", None, None;
    WP_F1: "WP-F1", "k5n5/6P5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_F1_CONTROL: "WP-F1-control", "k11/6n5/6P5/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_A: "WP-A", "k11/12/4p1pp4/4N1+H1+D3/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_LANCE_ENTRY: "WP-lance-entry", "k11/12/12/12/6L5/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_LANCE: "WP-lance", "k11/6L5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_LANCE_CAPTURE: "WP-lance-capture", "k5p5/6L5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_LANCE_WAIT: "WP-lance-wait", "k11/12/12/12/6L5/12/12/12/12/12/12/K11 b - 1 -", "6e6b 12a12b", None, None;
    WP_PAWN: "WP-pawn", "k11/6P5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_PAWN_CAPTURE: "WP-pawn-capture", "k5p5/6P5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_GO: "WP-go", "k11/6I5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_GO_CAPTURE: "WP-go-capture", "k5p5/6I5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_GO_WAIT: "WP-go-wait", "k11/6p5/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a 6c6b 12a12b", None, None;
    WP_SILVER: "WP-silver", "k11/6S5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_PROMOTED_LANCE: "WP-promoted-lance", "k11/6+L5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_PROMOTED_GO: "WP-promoted-go", "k11/6+I5/12/12/12/12/12/12/12/12/12/K11 b - 1 -", "", None, None;
    WP_D: "WP-D", "k11/12/12/12/6G5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d7d 12b12a", None, None;
    WP_D_PAWN: "WP-D-pawn", "k11/12/12/12/6P5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a", None, None;
    WP_D_OUTSIDE: "WP-D-outside", "k11/12/12/12/6G5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d7d 12b12a 7d7e 12a12b", None, None;
    WP_E_GO: "WP-E-go", "k11/12/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b", None, None;
    WP_E_MARK_EARLY: "WP-E-mark-early", "k11/12/6p5/6P5/12/12/12/12/12/12/12/K11 b - 1 6d", "", None, Some("6d");
    WP_E_MARK_QUIET: "WP-E-mark-quiet", "k11/6P5/12/12/12/12/12/12/12/12/12/K11 b - 1 6b", "", None, Some("6b");
    WP_E_MARK_TAKE: "WP-E-mark-take", "k5p5/6P5/12/12/12/12/12/12/12/12/12/K11 b - 1 6b", "", None, Some("6b");
    // P-E の D2 の歩兵には、入陣の来歴が分かる TB1〜3 を使う。
    TB1: "TB1", "k11/12/6p5/12/6P5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b", None, None;
    TB2: "TB2", "k11/6p5/12/12/6P5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a", None, None;
    TB3: "TB3", "k11/12/6p5/12/6P5/12/12/12/12/12/12/1K10 b - 1 -", "6e6d 12a12b 11l11k 12b12a", None, None;
    // trajectories.md の D2。TC3 と TC4 は検査用の着手の直前で分ける。
    TA: "TA", "k11/12/12/12/6P5/2n9/12/2R9/12/12/12/K11 b - 1 -", "10h10f 12a12b 6e6d", None, None;
    TC1: "TC1", "k11/12/12/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b", None, None;
    TC2: "TC2", "k11/12/12/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 12l12k 12b12a", None, None;
    TC3_TAKE: "TC3-take", "k11/12/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b", None, None;
    TC3_NEXT: "TC3-next", "k11/12/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a", None, None;
    TC4_RELIEF: "TC4-relief", "k11/12/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a 6c6b 12a12b", None, None;
    TC4_BACK: "TC4-back", "k11/12/6p5/12/6I5/12/12/12/12/12/12/K11 b - 1 -", "6e6d 12a12b 6d6c 12b12a 6c6b 12a12b 6b6a 12b12a", None, None;
}

pub(super) static WL1: &[&Fixture] = &[&WL1_DEST, &WL1_MID, &WL1_IGUI, &WL1_DOUBLE, &WL1_FAR];
pub(super) static WL2: &[&Fixture] = &[&WL2_NEW, &WL2_KIRIN_PLAIN, &WL2_NONKIRIN];
pub(super) static WL3_WITH_RECORD: &[&Fixture] = &[&WL3_SOLE_RECORD, &WL3_VALUE_RECORD];
pub(super) static WP1: &[&Fixture] = &[
    &WP_LANCE_ENTRY,
    &WP_LANCE,
    &WP_LANCE_CAPTURE,
    &WP_PAWN,
    &WP_PAWN_CAPTURE,
    &WP_GO,
    &WP_GO_CAPTURE,
    &WP_D,
];
pub(super) const COLORS: [Color; 2] = [Color::Black, Color::White];

pub(super) fn positions<'a>(
    fixtures: impl IntoIterator<Item = &'a &'static Fixture>,
) -> impl Iterator<Item = &'static PositionMoves> {
    fixtures
        .into_iter()
        .flat_map(|&fixture| COLORS.map(|side| fixture.at(side)))
}

pub(super) fn square(text: &str, side: Color) -> Square {
    let (file, rank) = text.split_at(text.len() - 1);
    let square = Square::new(12 - file.parse::<u8>().unwrap(), b'l' - rank.as_bytes()[0]).unwrap();
    if side == Color::White {
        swap_square(square)
    } else {
        square
    }
}

// 経由升は盤面や生成器から推定せず、表で名指しした升を使う。
pub(super) fn named_move(text: &str, side: Color) -> Move {
    let (text, promote) = text.strip_suffix('+').map_or((text, false), |s| (s, true));
    let mut squares = text
        .split_inclusive(|ch: char| ch.is_ascii_lowercase())
        .map(|text| square(text, side));
    let from = squares.next().unwrap();
    let second = squares.next().unwrap();
    let (mid, to) = squares
        .next()
        .map_or((None, second), |to| (Some(second), to));
    assert!(squares.next().is_none(), "invalid witness move: {text}");
    Move {
        from,
        mid,
        to,
        promote,
    }
}

pub(super) fn sampled_positions() -> impl Iterator<Item = Position> {
    [
        &WL1_DEST,
        &WL1_MID,
        &WL2_NEW,
        &WL3_SOLE,
        &WL3_SLIDER,
        &WL3_VALUE_RECORD,
        &WP_LANCE_ENTRY,
        &WP_F1,
    ]
    .into_iter()
    .enumerate()
    .flat_map(|(index, fixture)| {
        let seed = 0x5245_4c41_5449_4f4e + index as u64;
        let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
        let generator = MoveGenerator::standard();
        let mut source = fixture.at(Color::Black).position(0).clone();
        let mut reflected = fixture.at(Color::White).position(0).clone();
        let mut moves = Vec::new();
        (0..3).flat_map(move |ply| {
            moves.clear();
            generator.generate_moves(&source, &mut moves);
            let order = |square: Square| (12 - square.file(), 12 - square.rank());
            moves.sort_unstable_by_key(|mv| {
                (order(mv.from), mv.mid.map(order), order(mv.to), mv.promote)
            });
            let chosen = moves[rng.next() as usize % moves.len()];
            for (position, mv) in [(&mut source, chosen), (&mut reflected, swap_move(chosen))] {
                apply_preparation(position, &[mv], &generator, fixture.name, ply);
            }
            [source.clone(), reflected.clone()]
        })
    })
}

// witnesses.md 01–27, 49–73. 複数の関係のうち一つが絶対の期待を担当する。
// 28–48 は下の L-G/L-H の表、TB1〜3 の deferred-pawn-last-rank-only 側は P-E の表で検査する。
// 省略した基準は lion-counter:protected/promotion:standard、修飾はなし。n=不成、b=2版、y=成、0=どちらもなし。
type AbsoluteRow = (
    &'static str,
    &'static Fixture,
    bool,
    &'static str,
    &'static str,
);
static ABSOLUTE: &[AbsoluteRow] = &[
    (
        "L-B",
        &WL1_DEST,
        false,
        "5h9h",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_DEST,
        true,
        "5h9h",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-A",
        &WL1_DEST,
        false,
        "6g6f",
        "lion-counter:protected=0 lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n",
    ),
    (
        "L-A",
        &WL1_DEST,
        true,
        "6g6f",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n",
    ),
    (
        "F2",
        &WL1_DEST,
        false,
        "6g6e",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-B",
        &WL1_DEST,
        false,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_DEST,
        true,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-B",
        &WL1_DEST,
        false,
        "8i9h10g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_DEST,
        true,
        "8i9h10g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-B",
        &WL1_MID,
        false,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_MID,
        true,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-B",
        &WL1_IGUI,
        false,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_IGUI,
        true,
        "9i9h9g",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-B",
        &WL1_DOUBLE,
        false,
        "9i9h9i",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-B",
        &WL1_DOUBLE,
        true,
        "9i9h9i",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-A",
        &WL1_FAR,
        false,
        "6h6f",
        "lion-counter:protected=0 lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0",
    ),
    (
        "F3",
        &WL1_FAR,
        true,
        "6h6f",
        "lion-counter:protected=0 lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0 lion-counter:protected+kirin-promotion-recapture=0 kirin-promotion-recapture+lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-E",
        &WL2_NEW,
        false,
        "5k6j",
        "lion-counter:protected=0 lion-counter:protected+kirin-promotion-recapture=n lion-counter:protected-non-lion=0 kirin-promotion-recapture+lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-E",
        &WL2_NEW,
        true,
        "5k6j",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n",
    ),
    (
        "L-E",
        &WL2_NEW,
        false,
        "6l6j",
        "lion-counter:protected=0 lion-counter:protected+kirin-promotion-recapture=0 lion-counter:protected-non-lion=0 kirin-promotion-recapture+lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-E",
        &WL2_NEW,
        true,
        "6l6j",
        "lion-counter:protected=0 lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0",
    ),
    (
        "L-E",
        &WL2_NEW,
        false,
        "11j9j",
        "lion-counter:protected=0 lion-counter:protected+kirin-promotion-recapture=0 lion-counter:protected-non-lion=0 kirin-promotion-recapture+lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-E",
        &WL2_NEW,
        true,
        "11j9j",
        "lion-counter:protected=n lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n",
    ),
    (
        "L-E",
        &WL2_KIRIN_PLAIN,
        false,
        "5k6j",
        "lion-counter:protected=n lion-counter:protected+kirin-promotion-recapture=n lion-counter:protected-non-lion=n kirin-promotion-recapture+lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-E",
        &WL2_KIRIN_PLAIN,
        false,
        "11j9j",
        "lion-counter:protected=0 lion-counter:protected+kirin-promotion-recapture=0 lion-counter:protected-non-lion=0 kirin-promotion-recapture+lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "L-E",
        &WL2_NONKIRIN,
        false,
        "5k6j",
        "lion-counter:protected=n lion-counter:protected+kirin-promotion-recapture=n lion-counter:protected-non-lion=n kirin-promotion-recapture+lion-counter:protected-non-lion=n lion-counter:unconditional-non-lion=n lion-counter:unconditional-non-lion+kirin-promotion-recapture=n",
    ),
    (
        "L-E",
        &WL2_NONKIRIN,
        false,
        "11j9j",
        "lion-counter:protected=0 lion-counter:protected+kirin-promotion-recapture=0 lion-counter:protected-non-lion=0 kirin-promotion-recapture+lion-counter:protected-non-lion=0 lion-counter:unconditional-non-lion=0 lion-counter:unconditional-non-lion+kirin-promotion-recapture=0",
    ),
    (
        "F1",
        &WP_F1,
        false,
        "6b6a",
        "promotion:standard=b promotion:standard+forced-last-rank-promotion=y",
    ),
    (
        "F1",
        &WP_F1_CONTROL,
        false,
        "6c6b",
        "promotion:standard=b promotion:standard+forced-last-rank-promotion=b",
    ),
    ("P-A", &WP_A, false, "6d6c6b", "all=n"),
    ("P-A", &WP_A, false, "4d5c6b", "all=n"),
    ("P-A", &WP_A, false, "8d8c8b", "all=n"),
    (
        "P-C",
        &WP_LANCE_ENTRY,
        false,
        "6e6a",
        "promotion:standard=b promotion:standard+lance-last-rank-rescue=b promotion:standard+forced-last-rank-promotion=y promotion:standard+lance-last-rank-rescue+forced-last-rank-promotion=y promotion:one-move-recovery=b promotion:one-move-recovery+forced-last-rank-promotion=y promotion:zone-with-entry-delay=b promotion:zone-with-entry-delay+forced-last-rank-promotion=y",
    ),
    (
        "P-C",
        &WP_LANCE,
        false,
        "6b6a",
        "promotion:standard=n promotion:standard+lance-last-rank-rescue=b promotion:standard+forced-last-rank-promotion=n promotion:standard+lance-last-rank-rescue+forced-last-rank-promotion=y",
    ),
    (
        "P-C",
        &WP_LANCE_CAPTURE,
        false,
        "6b6a",
        "promotion:standard=b promotion:standard+lance-last-rank-rescue=b promotion:standard+forced-last-rank-promotion=y promotion:standard+lance-last-rank-rescue+forced-last-rank-promotion=y",
    ),
    (
        "P-C",
        &WP_LANCE_WAIT,
        false,
        "6b6a",
        "promotion:one-move-recovery=n promotion:one-move-recovery+lance-last-rank-rescue=b promotion:one-move-recovery+forced-last-rank-promotion=n promotion:one-move-recovery+lance-last-rank-rescue+forced-last-rank-promotion=y",
    ),
    (
        "P-B",
        &WP_PAWN,
        false,
        "6b6a",
        "promotion:standard=b promotion:standard+forced-last-rank-promotion=y promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion=n promotion:one-move-recovery=b promotion:one-move-recovery+forced-last-rank-promotion=y",
    ),
    (
        "P-B",
        &WP_PAWN_CAPTURE,
        false,
        "6b6a",
        "promotion:standard=b promotion:standard+forced-last-rank-promotion=y promotion:one-move-recovery=b promotion:one-move-recovery+forced-last-rank-promotion=y promotion:zone-with-entry-delay=b promotion:zone-with-entry-delay+forced-last-rank-promotion=y",
    ),
    (
        "P-C",
        &WP_GO,
        false,
        "6b6a",
        "promotion:standard=n promotion:standard+go-between-last-rank-rescue=b promotion:standard+forced-last-rank-promotion=n promotion:standard+go-between-last-rank-rescue+forced-last-rank-promotion=b",
    ),
    (
        "P-C",
        &WP_GO_CAPTURE,
        false,
        "6b6a",
        "promotion:standard=b promotion:standard+go-between-last-rank-rescue=b promotion:standard+forced-last-rank-promotion=b promotion:standard+go-between-last-rank-rescue+forced-last-rank-promotion=b",
    ),
    (
        "P-C",
        &WP_GO_WAIT,
        false,
        "6b6a",
        "promotion:one-move-recovery=n promotion:one-move-recovery+go-between-last-rank-rescue=b promotion:one-move-recovery+forced-last-rank-promotion=n promotion:one-move-recovery+go-between-last-rank-rescue+forced-last-rank-promotion=b",
    ),
    (
        "P-C",
        &WP_SILVER,
        false,
        "6b6a",
        "promotion:standard=n promotion:standard+lance-last-rank-rescue+go-between-last-rank-rescue+forced-last-rank-promotion=n promotion:one-move-recovery=b promotion:one-move-recovery+lance-last-rank-rescue+go-between-last-rank-rescue+forced-last-rank-promotion=b promotion:zone-with-entry-delay=b promotion:zone-with-entry-delay+lance-last-rank-rescue+go-between-last-rank-rescue+forced-last-rank-promotion=b",
    ),
    ("P-C", &WP_PROMOTED_LANCE, false, "6b6a", "all=n"),
    ("P-C", &WP_PROMOTED_GO, false, "6b6a", "all=n"),
    (
        "P-D",
        &WP_D,
        false,
        "7d7e",
        "promotion:standard=n promotion:one-move-recovery=n promotion:zone-with-entry-delay=b",
    ),
    (
        "P-D",
        &WP_D,
        false,
        "7d7c",
        "promotion:standard=n promotion:one-move-recovery=b promotion:zone-with-entry-delay=b",
    ),
    (
        "P-D",
        &WP_D_PAWN,
        false,
        "6c6b",
        "promotion:standard=n promotion:one-move-recovery=b promotion:zone-with-entry-delay=b",
    ),
    (
        "P-D",
        &WP_D_OUTSIDE,
        false,
        "7e7f",
        "promotion:standard=n promotion:one-move-recovery=n promotion:zone-with-entry-delay=n",
    ),
    (
        "P-E",
        &WP_E_GO,
        false,
        "6d6c",
        "promotion:one-move-recovery=b promotion:one-move-recovery+deferred-pawn-last-rank-only=b",
    ),
    (
        "P-E",
        &WP_E_MARK_EARLY,
        false,
        "6d6c",
        "promotion:standard+deferred-pawn-last-rank-only=n promotion:one-move-recovery+deferred-pawn-last-rank-only=n promotion:zone-with-entry-delay+deferred-pawn-last-rank-only=n",
    ),
    (
        "P-E",
        &WP_E_MARK_QUIET,
        false,
        "6b6a",
        "promotion:standard+deferred-pawn-last-rank-only=n promotion:zone-with-entry-delay+deferred-pawn-last-rank-only=y",
    ),
    (
        "P-E",
        &WP_E_MARK_TAKE,
        false,
        "6b6a",
        "promotion:standard+deferred-pawn-last-rank-only=y promotion:one-move-recovery+deferred-pawn-last-rank-only=y promotion:zone-with-entry-delay+deferred-pawn-last-rank-only=y",
    ),
];

fn explicit_codes(text: &str) -> Codes {
    let mut bits = text.split('+').fold(0, |bits, code| {
        bits | bit(RuleOption::ALL
            .into_iter()
            .find(|option| option.to_string() == code)
            .unwrap())
    });
    if bits
        & (bit(RuleOption::LionCounterProtected)
            | bit(RuleOption::LionCounterProtectedNonLion)
            | bit(RuleOption::LionCounterUnconditionalNonLion))
        == 0
    {
        bits |= bit(RuleOption::LionCounterProtected);
    }
    if bits
        & (bit(RuleOption::PromotionStandard)
            | bit(RuleOption::PromotionOneMoveRecovery)
            | bit(RuleOption::PromotionZoneWithEntryDelay))
        == 0
    {
        bits |= bit(RuleOption::PromotionStandard);
    }
    Codes(bits)
}

pub(super) fn assert_absolute(relation: &str) {
    check_absolute_rows(relation, ABSOLUTE.iter().filter(|row| row.0 == relation));
}

pub(super) fn assert_absolute_count(relation: &str, expected: usize) {
    let counts = check_absolute_rows(relation, ABSOLUTE.iter().filter(|row| row.0 == relation));
    assert_eq!(
        counts, [expected; 2],
        "{relation}: absolute rows (Black, White)"
    );
}

// witnesses.md 03–04, 16–17: 隣接と非隣接を記録の有無で比べる。
pub(super) fn assert_lc_witnesses() {
    let rows = ABSOLUTE.iter().filter(|&&(owner, _, _, text, _)| {
        (owner == "L-A" && text == "6g6f") || (matches!(owner, "L-A" | "F3") && text == "6h6f")
    });
    assert_eq!(
        check_absolute_rows("L-C", rows),
        [4; 2],
        "L-C: absolute rows"
    );
}

// witnesses.md 01–04: 非獅子と隣接獅子の取り返しを記録の有無で比べる。
pub(super) fn assert_ld_witnesses() {
    let rows = ABSOLUTE.iter().filter(|&&(owner, _, _, text, _)| {
        (owner == "L-B" && text == "5h9h") || (owner == "L-A" && text == "6g6f")
    });
    assert_eq!(
        check_absolute_rows("L-D", rows),
        [4; 2],
        "L-D: absolute rows"
    );
}

fn check_absolute_rows(
    relation: &str,
    rows: impl Iterator<Item = &'static AbsoluteRow>,
) -> [usize; 2] {
    let mut rows = rows.peekable();
    let mut counts = [0; 2];
    assert!(
        rows.peek().is_some(),
        "{relation}: no absolute witness rows"
    );
    for &(_, fixture, clear, text, expectations) in rows {
        assert!(
            !expectations.trim().is_empty(),
            "{relation} {} {text}: no absolute expectations",
            fixture.name
        );
        for (side_index, side) in COLORS.into_iter().enumerate() {
            let position = fixture.at(side);
            let shape = Shape::from(named_move(text, side));
            for expectation in expectations.split_whitespace() {
                let (codes, label) = expectation.split_once('=').unwrap();
                let explicit = (codes != "all").then(|| explicit_codes(codes));
                let expected = match label {
                    "0" => Versions::NONE,
                    "n" => Versions::PLAIN,
                    "y" => Versions::PROMOTED,
                    "b" => Versions::BOTH,
                    _ => panic!("unknown versions: {label}"),
                };
                let mut checked = false;
                for (index, case) in all_rules().iter().enumerate() {
                    if explicit.is_some_and(|expected| case.codes != expected) {
                        continue;
                    }
                    checked = true;
                    let actual = versions_at(position.moves_at(index, clear), shape);
                    if actual != expected {
                        position.fail_at(
                            &format!("{relation} {}: expected vs. actual", fixture.name),
                            index,
                            clear,
                            &[case.codes],
                            ShapeDiff {
                                shape,
                                left: expected,
                                right: actual,
                            },
                        );
                    }
                }
                assert!(checked, "{}: no rule set matches {codes}", fixture.name);
            }
            counts[side_index] += 1;
        }
    }
    counts
}

// witnesses.md 28–40. 経由駒が利くかと、各版の絶対の期待を独立に宣言する。
pub(super) struct LgCase {
    pub(super) fixture: &'static Fixture,
    pub(super) take: &'static str,
    pub(super) supports: bool,
    pub(super) off: Versions,
    pub(super) on: Versions,
    pub(super) jump: Versions,
    pub(super) untransformed_jump: Option<Versions>,
}

pub(super) static L_G: &[LgCase] = &{
    use Versions as V;
    [
        LgCase {
            fixture: &WL3_SOLE,
            take: "6h6g6f",
            supports: true,
            off: V::NONE,
            on: V::PLAIN,
            jump: V::PLAIN,
            untransformed_jump: None,
        },
        LgCase {
            fixture: &WL3_SOLE_RECORD,
            take: "6h6g6f",
            supports: true,
            off: V::NONE,
            on: V::PLAIN,
            jump: V::PLAIN,
            untransformed_jump: None,
        },
        LgCase {
            fixture: &WL3_PAWN_OFFLINE,
            take: "6f5g5h",
            supports: true,
            off: V::NONE,
            on: V::PLAIN,
            jump: V::PLAIN,
            untransformed_jump: None,
        },
        LgCase {
            fixture: &WL3_NOT_FOOT,
            take: "6h6g6f",
            supports: false,
            off: V::PLAIN,
            on: V::PLAIN,
            jump: V::PLAIN,
            untransformed_jump: None,
        },
        LgCase {
            fixture: &WL3_OTHER_FOOT,
            take: "6h6g6f",
            supports: true,
            off: V::NONE,
            on: V::NONE,
            jump: V::NONE,
            untransformed_jump: None,
        },
        LgCase {
            fixture: &WL3_SLIDER,
            take: "6h5g6f",
            supports: false,
            off: V::NONE,
            on: V::NONE,
            jump: V::NONE,
            untransformed_jump: Some(V::PLAIN),
        },
    ]
};

// witnesses.md 41–48. 付け喰いの行は p と p⁻ の両方で検査する。
pub(super) static L_H: &[(&Fixture, &str, Versions)] = &[
    (&WL3_VALUE, "6h5g6f", Versions::PLAIN),
    (&WL3_VALUE, "6h6f", Versions::NONE),
    (&WL3_VALUE_PAWN, "6h5g6f", Versions::NONE),
    (&WL3_VALUE_RECORD, "6h5g6f", Versions::PLAIN),
    (&WL3_VALUE_RECORD, "6h6f", Versions::NONE),
    (&WL3_VALUE_STRAIGHT, "6h6g6f", Versions::PLAIN),
    (&WL3_VALUE_STRAIGHT, "6h6f", Versions::NONE),
];

// P-C/P-D の比較に使う着手。P-D-pawn は deferred-pawn-last-rank-only では保留が残る。
pub(super) static P_C: &[(&Fixture, &str)] = &[
    (&WP_LANCE_ENTRY, "6e6a"),
    (&WP_LANCE, "6b6a"),
    (&WP_LANCE_CAPTURE, "6b6a"),
    (&WP_LANCE_WAIT, "6b6a"),
    (&WP_GO, "6b6a"),
    (&WP_GO_CAPTURE, "6b6a"),
    (&WP_GO_WAIT, "6b6a"),
    (&WP_SILVER, "6b6a"),
    (&WP_PROMOTED_LANCE, "6b6a"),
    (&WP_PROMOTED_GO, "6b6a"),
];
pub(super) static P_D: &[(&Fixture, &str, bool)] = &[
    (&WP_D, "7d7e", false),
    (&WP_D, "7d7c", false),
    (&WP_D_PAWN, "6c6b", true),
    (&WP_D_OUTSIDE, "7e7f", false),
];
