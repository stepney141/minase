//! 獅子特殊規則とローカルルールのテスト。
//! 期待値の根拠はchu-shogi.md第13条から第16条、および第29条である。
//! 座標は筋1〜12、段a〜lの表記をmsqで盤座標へ変換して用いる。

use crate::board::Square;
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::Position;
use crate::rules::{MoveRules, RuleOption, Rules};
use crate::test_util::{position_from_codes, sq};

// ---------- 共通の補助 ----------

/// 筋1〜12、段a〜lで表した座標を盤座標へ変換する。段aが後手側最奥。
fn msq(file: u8, rank: char) -> Square {
    sq(file - 1, 11 - (rank as u8 - b'a'))
}

fn piece(color: Color, kind: PieceKind) -> PieceCode {
    PieceCode::new(color, kind).expect("fixture uses an unpromoted-capable kind")
}

/// 麒麟由来の成獅子(第17条。同一側2枚目以降の獅子はこの形で置く)。
fn promoted_lion(color: Color) -> PieceCode {
    PieceCode::new_promoted(color, PieceKind::Lion).unwrap()
}

/// 先手王将12l・後手玉将1aを加えて局面を構築する。
fn fixture(side_to_move: Color, pieces: &[(Square, PieceCode)]) -> Position {
    let mut all = vec![
        (msq(12, 'l'), piece(Color::Black, PieceKind::King)),
        (msq(1, 'a'), piece(Color::White, PieceKind::King)),
    ];
    all.extend_from_slice(pieces);
    position_from_codes(side_to_move, &all)
}

/// 基準規則として標準規則＋repetition:fourfold-drawを用いる。
fn base() -> MoveRules {
    Rules::JCSA.moves
}

fn rules_of(codes: &[RuleOption]) -> MoveRules {
    crate::rules::tests::options_for_test(codes).moves
}

fn mv(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn mv2(from: Square, mid: Square, to: Square) -> Move {
    Move {
        from,
        mid: Some(mid),
        to,
        promote: false,
    }
}

fn mvp(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: true,
    }
}

/// 居喰い(第3条14号)の正準形。第1段階で隣接駒を取り元の升へ戻る。
fn igui(from: Square, victim: Square) -> Move {
    Move {
        from,
        mid: Some(victim),
        to: from,
        promote: false,
    }
}

/// じっと(第3条13号)の正準形。Minaseは経由升によらず単一のfrom==to形で表す。
fn jitto(from: Square) -> Move {
    Move {
        from,
        mid: None,
        to: from,
        promote: false,
    }
}

fn generated(rules: MoveRules, position: &Position) -> Vec<Move> {
    let mut moves = Vec::new();
    MoveGenerator::new(rules).generate_moves(position, &mut moves);
    moves
}

fn is_legal(rules: MoveRules, position: &Position, candidate: Move) -> bool {
    MoveGenerator::new(rules).is_legal_move(position, candidate, &mut Vec::new(), &mut Vec::new())
}

/// 通常の駒だけは直接判定と全生成が別の経路を通るため、代表例を両方で確かめる。
fn assert_legality_and_generation(rules: MoveRules, position: &Position, mv: Move, expected: bool) {
    assert_eq!(is_legal(rules, position, mv), expected, "direct: {mv:?}");
    assert_eq!(
        generated(rules, position).contains(&mv),
        expected,
        "generation: {mv:?}"
    );
}

/// 指定升の駒を取る着手だけを合法手集合から抽出する(符号化に依存しない観測)。
fn captures_of(rules: MoveRules, position: &Position, target: Square) -> Vec<Move> {
    generated(rules, position)
        .into_iter()
        .filter(|&candidate| {
            position
                .captured_squares(candidate)
                .into_iter()
                .flatten()
                .any(|square| square == target)
        })
        .collect()
}

/// 直接判定で合法性を確認したうえで着手を適用する。
fn play(rules: MoveRules, position: &mut Position, chosen: Move) {
    assert!(is_legal(rules, position, chosen), "{chosen:?}");
    position.make_move_unchecked(chosen, rules);
}

// ---------- 共有フィクスチャ ----------

/// F1系: 後手獅子6d・先手獅子6f(距離2・非隣接)・先手金将7g(6fの足)。手番後手。
fn f1(extra: &[(Square, PieceCode)]) -> Position {
    let mut pieces = vec![
        (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
        (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
        (msq(7, 'g'), piece(Color::Black, PieceKind::GoldGeneral)),
    ];
    pieces.extend_from_slice(extra);
    fixture(Color::White, &pieces)
}

/// F9系: 後手獅子6c・飛車9a(・銅将5b)／先手獅子9f・飛車6i。手番後手。
fn f9(with_copper: bool) -> Position {
    let mut pieces = vec![
        (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
        (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
        (msq(9, 'f'), piece(Color::Black, PieceKind::Lion)),
        (msq(6, 'i'), piece(Color::Black, PieceKind::Rook)),
    ];
    if with_copper {
        pieces.push((msq(5, 'b'), piece(Color::White, PieceKind::CopperGeneral)));
    }
    fixture(Color::White, &pieces)
}

/// F11系の駒組: 先手麒麟6e(・竪行6h)／後手獅子6c・金将5b。
fn f11_pieces(with_vertical_mover: bool) -> Vec<(Square, PieceCode)> {
    let mut pieces = vec![
        (msq(6, 'e'), piece(Color::Black, PieceKind::Kirin)),
        (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
        (msq(5, 'b'), piece(Color::White, PieceKind::GoldGeneral)),
    ];
    if with_vertical_mover {
        pieces.push((msq(6, 'h'), piece(Color::Black, PieceKind::VerticalMover)));
    }
    pieces
}

/// F11: 手番先手。麒麟は6cへ跳んで獅子を取り、敵陣(段a〜d)で成れる。
fn f11(with_vertical_mover: bool) -> Position {
    fixture(Color::Black, &f11_pieces(with_vertical_mover))
}

/// F11a: F11に先手の既存の獅子9f(・銀将9g=9fの足)と後手飛車9aを加える。手番先手。
fn f11a(existing_lion: PieceCode, with_silver: bool) -> Position {
    let mut pieces = f11_pieces(true);
    pieces.push((msq(9, 'f'), existing_lion));
    pieces.push((msq(9, 'a'), piece(Color::White, PieceKind::Rook)));
    if with_silver {
        pieces.push((msq(9, 'g'), piece(Color::Black, PieceKind::SilverGeneral)));
    }
    fixture(Color::Black, &pieces)
}

/// F12系: 先手獅子6h／後手獅子6f・経由駒6g(任意)・金将7e(任意=6fの足)。手番先手。
fn f12(mid_piece: Option<PieceKind>, with_gold: bool) -> Position {
    let mut pieces = vec![
        (msq(6, 'h'), piece(Color::Black, PieceKind::Lion)),
        (msq(6, 'f'), piece(Color::White, PieceKind::Lion)),
    ];
    if let Some(kind) = mid_piece {
        pieces.push((msq(6, 'g'), piece(Color::White, kind)));
    }
    if with_gold {
        pieces.push((msq(7, 'e'), piece(Color::White, PieceKind::GoldGeneral)));
    }
    fixture(Color::Black, &pieces)
}

/// F13: 先手獅子6d／後手獅子6f・歩兵6e(6fの唯一の足)。手番先手。
fn f13() -> Position {
    fixture(
        Color::Black,
        &[
            (msq(6, 'd'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'e'), piece(Color::White, PieceKind::Pawn)),
        ],
    )
}

/// F15: 後手獅子6d・銀将6e・銅将5c(6dの足)・飛車9a／先手獅子6f・成獅子9f。手番後手。
fn f15() -> Position {
    fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'e'), piece(Color::White, PieceKind::SilverGeneral)),
            (msq(5, 'c'), piece(Color::White, PieceKind::CopperGeneral)),
            (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(9, 'f'), promoted_lion(Color::Black)),
        ],
    )
}

/// F16: 後手獅子6c・銅将5b(6cの足)・飛車9a／先手獅子3f・横行2c・成獅子9f。手番後手。
fn f16() -> Position {
    fixture(
        Color::White,
        &[
            (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'b'), piece(Color::White, PieceKind::CopperGeneral)),
            (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
            (msq(3, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(2, 'c'), piece(Color::Black, PieceKind::SideMover)),
            (msq(9, 'f'), promoted_lion(Color::Black)),
        ],
    )
}

/// F17: 後手獅子6c・銅将5b(6cの足)・飛車9a／先手獅子6d(6cに隣接)・成獅子9f。手番後手。
fn f17() -> Position {
    fixture(
        Color::White,
        &[
            (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'b'), piece(Color::White, PieceKind::CopperGeneral)),
            (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
            (msq(6, 'd'), piece(Color::Black, PieceKind::Lion)),
            (msq(9, 'f'), promoted_lion(Color::Black)),
        ],
    )
}

/// F19: 後手獅子6c(足なし)・飛車9a／先手獅子6e・横行2c・成獅子9f。手番後手。
fn f19() -> Position {
    fixture(
        Color::White,
        &[
            (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
            (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
            (msq(6, 'e'), piece(Color::Black, PieceKind::Lion)),
            (msq(2, 'c'), piece(Color::Black, PieceKind::SideMover)),
            (msq(9, 'f'), promoted_lion(Color::Black)),
        ],
    )
}

/// 後手飛車9aで先手成獅子9fを取り、残る後手獅子6cを先手が取り返す直前の局面。
fn senjishi_reply_position(
    capturer: PieceCode,
    from: Square,
    defenders: &[(Square, PieceCode)],
) -> Position {
    let mut pieces = vec![
        (msq(6, 'c'), piece(Color::White, PieceKind::Lion)),
        (msq(9, 'a'), piece(Color::White, PieceKind::Rook)),
        (msq(9, 'f'), promoted_lion(Color::Black)),
        (from, capturer),
    ];
    pieces.extend_from_slice(defenders);
    let mut position = fixture(Color::White, &pieces);
    play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));
    position
}

/// 先手が6cの獅子を第1段階で取り、別の升へ進む獅子・角鷹・飛鷲の着手。
fn first_stage_lion_captures() -> [(PieceCode, Move); 3] {
    [
        (
            piece(Color::Black, PieceKind::Lion),
            mv2(msq(6, 'd'), msq(6, 'c'), msq(6, 'b')),
        ),
        (
            PieceCode::new_promoted(Color::Black, PieceKind::HornedFalcon).unwrap(),
            mv2(msq(6, 'd'), msq(6, 'c'), msq(6, 'b')),
        ),
        (
            PieceCode::new_promoted(Color::Black, PieceKind::SoaringEagle).unwrap(),
            mv2(msq(5, 'd'), msq(6, 'c'), msq(7, 'b')),
        ),
    ]
}

// ---------- 第13条 足の判定 ----------

#[test]
fn article_13_1_a_footed_lion_cannot_be_captured_by_a_lion_at_distance_two() {
    // 第13条1項・第14条2項に従い、金7gの利きが6fに届くため、後手獅子6d
    // が先手獅子6fを取る着手は経路のいかんによらず含まれない。
    let position = f1(&[]);

    assert!(captures_of(base(), &position, msq(6, 'f')).is_empty());
    // 禁止は相手獅子を取る着手だけに掛かる(境界)。
    assert!(is_legal(base(), &position, mv(msq(6, 'd'), msq(6, 'e'))));
}

#[test]
fn article_13_3_a_piece_that_cannot_reach_the_lion_square_is_not_a_foot() {
    // 第13条3項に従い、基準は隣接ではなく「駒本来の動きで獅子のいた升へ
    // 移動できるか」である。歩7fは6fの隣だが前(7e)へしか動けず足でない。
    let f3 = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(7, 'f'), piece(Color::Black, PieceKind::Pawn)),
        ],
    );
    assert!(is_legal(base(), &f3, mv(msq(6, 'd'), msq(6, 'f'))));

    // F3a: 歩6gの前は6fなので足となり、1升の置き換えで合法性が反転する。
    let f3a = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'g'), piece(Color::Black, PieceKind::Pawn)),
        ],
    );
    assert!(captures_of(base(), &f3a, msq(6, 'f')).is_empty());
}

#[test]
fn article_13_4_the_foot_is_judged_on_the_board_just_after_the_capture() {
    // 第13条4項に従い、着手前は飛車6bの利きが捕獲側の起点6dで遮られる
    // が、捕獲直後の仮想盤面では6dが空いて6fへ通るため足がある。着手前の
    // 利きで判定する実装を検出する。
    let f4 = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'b'), piece(Color::Black, PieceKind::Rook)),
        ],
    );
    assert!(captures_of(base(), &f4, msq(6, 'f')).is_empty());

    // 飛車を線外(5b)へ移すと足がなくなる(境界)。
    let off_line = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(5, 'b'), piece(Color::Black, PieceKind::Rook)),
        ],
    );
    assert!(is_legal(base(), &off_line, mv(msq(6, 'd'), msq(6, 'f'))));
}

#[test]
fn article_13_4_the_capturers_second_stage_move_does_not_block_a_sliding_foot() {
    // 第13条3・4項に従い、第1段階で獅子を取った直後の盤面で6cへの利きを調べる。
    // 第2段階で6bへ進んで飛車6aの利きを遮っても、7cへ進んでも、6cへの足は残る。
    // したがって、いずれの取り返しも第15条1項の先獅子によって禁止される。
    let position = senjishi_reply_position(
        piece(Color::Black, PieceKind::Lion),
        msq(6, 'd'),
        &[(msq(6, 'a'), piece(Color::White, PieceKind::Rook))],
    );

    assert!(!is_legal(
        base(),
        &position,
        mv2(msq(6, 'd'), msq(6, 'c'), msq(6, 'b'))
    ));
    assert!(!is_legal(
        base(),
        &position,
        mv2(msq(6, 'd'), msq(6, 'c'), msq(7, 'c'))
    ));
}

#[test]
fn article_13_4_a_defender_captured_after_the_lion_still_counts_as_a_foot() {
    // 第13条4項に従い、第1段階で獅子を取った直後には6bの駒が6cの足として残る。
    // 第2段階でその駒を取っても足は消えず、第15条1項の先獅子によって取り返しは禁止される。
    // 第16条8〜10項は第1段階で歩兵・仲人を取る場合の特例なので適用しない。
    for kind in [
        PieceKind::Pawn,
        PieceKind::GoBetween,
        PieceKind::GoldGeneral,
    ] {
        let position = senjishi_reply_position(
            piece(Color::Black, PieceKind::Lion),
            msq(6, 'd'),
            &[(msq(6, 'b'), piece(Color::White, kind))],
        );
        assert!(
            !is_legal(
                base(),
                &position,
                mv2(msq(6, 'd'), msq(6, 'c'), msq(6, 'b'))
            ),
            "captured defender: {kind:?}"
        );
    }
}

#[test]
fn article_13_5_a_foot_that_can_itself_be_captured_still_counts() {
    // 第13条5項に従い、足の金7gに後手飛車7aの当たりが掛かっていても
    // 足として扱う。足の駒の安全性は判定に関与しない(F1への単調性)。
    let position = f1(&[(msq(7, 'a'), piece(Color::White, PieceKind::Rook))]);

    assert!(captures_of(base(), &position, msq(6, 'f')).is_empty());
}

#[test]
fn article_13_6_a_king_as_the_only_foot_still_counts() {
    // 第13条6項・第8条3項に従い、取り返せるのは王将6gだけで、取り返し
    // 升6fには後手角3cの利きが通っているが、王駒であることだけを理由に足から
    // 除外しない。この局面のみ先手王将は12lでなく6gに置く(F5)。
    let f5 = position_from_codes(
        Color::White,
        &[
            (msq(1, 'a'), piece(Color::White, PieceKind::King)),
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(3, 'c'), piece(Color::White, PieceKind::Bishop)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'g'), piece(Color::Black, PieceKind::King)),
        ],
    );
    assert!(!is_legal(base(), &f5, mv(msq(6, 'd'), msq(6, 'f'))));

    // 王将を6fへ届かない7hへ移すと足がなくなる(境界)。
    let unreachable_king = position_from_codes(
        Color::White,
        &[
            (msq(1, 'a'), piece(Color::White, PieceKind::King)),
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(3, 'c'), piece(Color::White, PieceKind::Bishop)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(7, 'h'), piece(Color::Black, PieceKind::King)),
        ],
    );
    assert!(is_legal(
        base(),
        &unreachable_king,
        mv(msq(6, 'd'), msq(6, 'f'))
    ));
}

#[test]
fn article_13_7_the_foot_judgement_is_not_recursive() {
    // 第13条7項・第14条2項に従い、3枚獅子局面F6では成獅子6hは獅子の動き
    // で6fへ到達でき足である。金5eが6fへ利くため、取り返しへ第13〜16条を
    // 再帰適用すると足が否定されてしまうが、判定は仮想盤面での到達可能性
    // だけによる。金の有無で結果が変わらないこと(非再帰なら不変)も確認する。
    let with_gold = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'e'), piece(Color::White, PieceKind::GoldGeneral)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'h'), promoted_lion(Color::Black)),
        ],
    );
    // 金5e自身は非獅子として6fを取れる(第14条5項)ため、後手獅子の跳びだけを
    // 対象に観測する(空升経由の2段階は跳びへ正準化される)。
    assert!(!is_legal(base(), &with_gold, mv(msq(6, 'd'), msq(6, 'f'))));

    let without_gold = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'h'), promoted_lion(Color::Black)),
        ],
    );
    assert!(captures_of(base(), &without_gold, msq(6, 'f')).is_empty());
}

// ---------- 第14条 獅子による獅子の捕獲 ----------

#[test]
fn article_14_1_an_adjacent_lion_can_be_captured_unconditionally() {
    // 第14条1項・第16条12項に従い、隣接する相手獅子は足
    // (金7g)があっても取れ、付け喰いの成立を要しない。停止形と居喰い形の
    // 双方が含まれる。
    let f7 = fixture(
        Color::White,
        &[
            (msq(6, 'e'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(7, 'g'), piece(Color::Black, PieceKind::GoldGeneral)),
        ],
    );
    let stop = mv(msq(6, 'e'), msq(6, 'f'));
    assert!(is_legal(base(), &f7, igui(msq(6, 'e'), msq(6, 'f'))));

    // 獅子が獅子を取ったので先獅子は成立せず(第15条6項)、金7gで取り返せる。
    let mut position = f7;
    play(base(), &mut position, stop);
    assert_eq!(position.lion_capture_square(), None);
    assert_legality_and_generation(base(), &position, mv(msq(7, 'g'), msq(6, 'f')), true);
}

#[test]
fn article_14_6_promoted_lions_follow_the_same_capture_rules() {
    // 第14条6項・第17条に従い、麒麟由来の成獅子でも第13〜16条の判定は
    // 変わらない。(i)取る側が成獅子、(ii)取られる側が成獅子のいずれもF1と
    // 同じく非隣接・足ありの捕獲は含まれない。
    let promoted_capturer = fixture(
        Color::White,
        &[
            (msq(6, 'd'), promoted_lion(Color::White)),
            (msq(6, 'f'), piece(Color::Black, PieceKind::Lion)),
            (msq(7, 'g'), piece(Color::Black, PieceKind::GoldGeneral)),
        ],
    );
    assert!(captures_of(base(), &promoted_capturer, msq(6, 'f')).is_empty());

    let promoted_target = fixture(
        Color::White,
        &[
            (msq(6, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), promoted_lion(Color::Black)),
            (msq(7, 'g'), piece(Color::Black, PieceKind::GoldGeneral)),
        ],
    );
    assert!(captures_of(base(), &promoted_target, msq(6, 'f')).is_empty());
}

#[test]
fn articles_14_5_and_15_1_an_eagle_may_capture_two_lions_and_triggers_senjishi() {
    // 第14条5項・第11条2・3項・第7条9項・第15条1項に従い、飛鷲は非獅子
    // なので2段階移動の各段階で足条件なく獅子を取れる。着手後は取った側に
    // 残る後手獅子9d(足=銅8c)へ先獅子が成立し、直後の「飛車9j×獅子9d」は
    // 含まれない。
    let mut position = fixture(
        Color::White,
        &[
            (
                msq(6, 'd'),
                PieceCode::new_promoted(Color::White, PieceKind::SoaringEagle).unwrap(),
            ),
            (msq(9, 'd'), piece(Color::White, PieceKind::Lion)),
            (msq(8, 'c'), piece(Color::White, PieceKind::CopperGeneral)),
            (msq(5, 'e'), piece(Color::Black, PieceKind::Lion)),
            (msq(4, 'f'), promoted_lion(Color::Black)),
            (msq(9, 'j'), piece(Color::Black, PieceKind::Rook)),
        ],
    );
    play(
        base(),
        &mut position,
        mv2(msq(6, 'd'), msq(5, 'e'), msq(4, 'f')),
    );
    assert_eq!(position.lion_capture_square(), Some(msq(4, 'f')));

    assert!(!is_legal(base(), &position, mv(msq(9, 'j'), msq(9, 'd'))));
}

// ---------- 第15条 先獅子 ----------

#[test]
fn article_15_1_and_2_first_stage_capture_depends_on_the_lion_square_foot() {
    // 足は第1段階で取った獅子の升6cで判定する（第13条3項、第15条1・2・9項）。
    // 銅5bは6cだけに利く。銅5cは居喰いの到達升、銅6aは2段階目の別升だけに利く。
    for (capturer, forward) in first_stage_lion_captures() {
        let stationary = igui(forward.from, msq(6, 'c'));
        for (reply, final_square_foot) in [(stationary, msq(5, 'c')), (forward, msq(6, 'a'))] {
            for (defender, legal) in [
                (Some(msq(5, 'b')), false),
                (Some(final_square_foot), true),
                (None, true),
            ] {
                let defenders =
                    defender.map(|square| (square, piece(Color::White, PieceKind::CopperGeneral)));
                let position = senjishi_reply_position(capturer, reply.from, defenders.as_slice());
                assert_eq!(
                    is_legal(base(), &position, reply),
                    legal,
                    "capturer: {capturer:?}, defender: {defender:?}, reply: {reply:?}"
                );
            }
        }
    }
}

#[test]
fn article_15_full_generation_and_direct_legality_agree_on_non_lion_recapture() {
    // 第15条2項(岡崎方式)に従い、残る獅子6cに足がなければ先獅子は
    // 成立せず、直後の取り返しが含まれる(非獅子の捕獲は第14条5項で無条件)。
    let recapture = mv(msq(6, 'i'), msq(6, 'c'));
    for (foot, legal) in [(true, false), (false, true)] {
        let mut position = f9(foot);
        play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));
        assert_legality_and_generation(base(), &position, recapture, legal);
    }
}

#[test]
fn articles_15_4_and_15_5_senjishi_lasts_only_for_the_very_next_move() {
    // 第15条4・5項・第3条12号に従い、禁止は直後の1手だけに
    // 及び、相手が別の着手を行った時点で消滅する。足(銅5b)は維持されたまま
    // でも、非獅子による捕獲に足は関係ない(第14条5項)。
    let mut position = f9(true);
    play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));
    assert!(!is_legal(base(), &position, mv(msq(6, 'i'), msq(6, 'c'))));

    // 先獅子は無関係な飛車の移動を妨げない。
    assert!(is_legal(base(), &position, mv(msq(6, 'i'), msq(6, 'd'))));

    play(base(), &mut position, mv(msq(12, 'l'), msq(12, 'k')));
    play(base(), &mut position, mv(msq(1, 'a'), msq(1, 'b')));

    assert!(is_legal(base(), &position, mv(msq(6, 'i'), msq(6, 'c'))));
}

#[test]
fn article_15_7_senjishi_can_protect_a_kirin_promoted_lion() {
    // 第15条7項・第15条1項・第18条1項に従い、麒麟6e→6c捕獲・成りの
    // 終了時、新しい成獅子6c自身に足(麒麟の去った6筋で開通した竪行6h。
    // 第13条4項)があるため、標準規則では先獅子が成立する。
    let mut promoted_case = f11(true);
    play(base(), &mut promoted_case, mvp(msq(6, 'e'), msq(6, 'c')));
    assert!(!is_legal(
        base(),
        &promoted_case,
        mv(msq(5, 'b'), msq(6, 'c'))
    ));

    // 境界(i): 不成なら盤上の6cは麒麟であり獅子ではないため保護されない。
    let mut unpromoted_case = f11(true);
    play(base(), &mut unpromoted_case, mv(msq(6, 'e'), msq(6, 'c')));
    assert!(is_legal(
        base(),
        &unpromoted_case,
        mv(msq(5, 'b'), msq(6, 'c'))
    ));

    // 境界(ii): 竪行6hがなければ成獅子6cに足がなく先獅子は成立しない。
    let mut footless_case = f11(false);
    play(base(), &mut footless_case, mvp(msq(6, 'e'), msq(6, 'c')));
    assert!(is_legal(
        base(),
        &footless_case,
        mv(msq(5, 'b'), msq(6, 'c'))
    ));
}

#[test]
fn articles_15_5_and_3_13_jitto_is_a_move_that_expires_senjishi() {
    // 第15条5項・第3条13号・第6条4項に従い、じっとは手番
    // 放棄ではなく合法な1手であり、「別の着手」として先獅子の禁止を消滅
    // させる。じっとを着手なしと扱い禁止を持続させる実装を検出する。
    let mut position = f16();
    play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));
    assert_eq!(position.lion_capture_square(), Some(msq(9, 'f')));
    assert!(!is_legal(base(), &position, mv(msq(2, 'c'), msq(6, 'c'))));

    play(base(), &mut position, jitto(msq(3, 'f')));
    assert_eq!(position.lion_capture_square(), None);
    play(base(), &mut position, mv(msq(1, 'a'), msq(1, 'b')));

    assert!(is_legal(base(), &position, mv(msq(2, 'c'), msq(6, 'c'))));
}

#[test]
fn article_15_9_senjishi_blocks_even_an_adjacent_lion_recapture() {
    // 第15条9項・第14条1項により、標準規則の先獅子は獅子による取り返しにも及び、
    // 隣接獅子を獅子で取る着手も直後の1手では認めない。
    let mut position = f17();
    play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));
    assert!(!is_legal(base(), &position, mv(msq(6, 'd'), msq(6, 'c'))));
}

#[test]
fn article_15_10_each_remaining_footed_lion_is_protected_independently() {
    // 第15条10項に従い、残る獅子ごとに足の有無を判定する。
    // 足のある新しい成獅子6cと既存の獅子9fの双方を保護する。
    let mut position = f11a(piece(Color::Black, PieceKind::Lion), true);
    play(base(), &mut position, mvp(msq(6, 'e'), msq(6, 'c')));
    assert!(!is_legal(base(), &position, mv(msq(5, 'b'), msq(6, 'c'))));
    assert!(!is_legal(base(), &position, mv(msq(9, 'a'), msq(9, 'f'))));

    // 境界: 銀9gを除くと獅子9fに足がなく、保護は獅子ごとの足条件による。
    let mut without_silver = f11a(piece(Color::Black, PieceKind::Lion), false);
    play(base(), &mut without_silver, mvp(msq(6, 'e'), msq(6, 'c')));
    assert!(is_legal(
        base(),
        &without_silver,
        mv(msq(9, 'a'), msq(9, 'f'))
    ));
    assert!(!is_legal(
        base(),
        &without_silver,
        mv(msq(5, 'b'), msq(6, 'c'))
    ));
}

// ---------- 第16条 付け喰い ----------

#[test]
fn articles_16_1_and_16_4_tsukegui_captures_a_footed_lion() {
    // 第16条1・2・4項・第14条2項に従い、第1段階で銀6gを取り第2段階で
    // 獅子6fを取る付け喰いは、足(金7e)があっても含まれる。直接跳びは経由升
    // の駒を取らない(第12条7項)ため付け喰いにならず、含まれない。
    let position = f12(Some(PieceKind::SilverGeneral), true);
    let tsukegui = mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f'));
    assert!(!is_legal(base(), &position, mv(msq(6, 'h'), msq(6, 'f'))));

    // 付け喰い後は足の金7eで取り返せる(第16条5項。獅子が取ったので先獅子は
    // 成立しない。第16条6項)。
    let mut after = position;
    play(base(), &mut after, tsukegui);
    assert_eq!(after.lion_capture_square(), None);
    assert!(is_legal(base(), &after, mv(msq(7, 'e'), msq(6, 'f'))));
}

#[test]
fn article_16_3_capturing_a_pawn_in_the_mid_square_is_not_tsukegui() {
    // 第16条3項・第14条2・3項に従い、歩兵経由では付け喰いが成立せず、
    // 足(金7e)があるため含まれない。第1段階終了時に両獅子が隣接する形に
    // なっても第14条1項の隣接例外は適用されない(隣接判定は着手開始時)。
    let f12a = f12(Some(PieceKind::Pawn), true);
    assert!(!is_legal(
        base(),
        &f12a,
        mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f'))
    ));

    // F12a′: 足がなければ同じ2段階移動は通常の連続捕獲として含まれる
    // (第14条3項。付け喰いの成立は不要)。
    let footless = f12(Some(PieceKind::Pawn), false);
    assert!(is_legal(
        base(),
        &footless,
        mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f'))
    ));
}

#[test]
fn articles_16_4_and_16_5_tsukegui_stands_even_if_a_sliding_foot_opens() {
    // 第16条4・5・6項・第13条4項に従い、経由捕獲で銀5gが消えると角3i
    // の斜線が6fへ開くが、付け喰いは足があっても成立し、直後に角で取り
    // 返せる(取り返されるリスクは合法性に影響しない)。
    let mut position = fixture(
        Color::Black,
        &[
            (msq(6, 'h'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'g'), piece(Color::White, PieceKind::SilverGeneral)),
            (msq(3, 'i'), piece(Color::White, PieceKind::Bishop)),
        ],
    );
    play(
        base(),
        &mut position,
        mv2(msq(6, 'h'), msq(5, 'g'), msq(6, 'f')),
    );

    // 獅子が取ったので先獅子は不成立(第16条6項)、角の取り返しが含まれる。
    assert_eq!(position.lion_capture_square(), None);
    assert_legality_and_generation(base(), &position, mv(msq(3, 'i'), msq(6, 'f')), true);
}

#[test]
fn articles_16_7_and_15_8_tsukegui_overrides_an_established_senjishi() {
    // 第16条7項・第15条8項に従い、成立済みの先獅子による
    // 捕獲禁止と第14条2項の足あり禁止の双方に、付け喰いが優先する。
    let mut position = f15();
    play(base(), &mut position, mv(msq(9, 'a'), msq(9, 'f')));

    let tsukegui = mv2(msq(6, 'f'), msq(6, 'e'), msq(6, 'd'));
    // 保護された獅子6dを取れる手は付け喰いだけであり、直接跳びは両禁止に
    // 服して含まれない(境界)。
    assert_eq!(captures_of(base(), &position, msq(6, 'd')), vec![tsukegui]);

    play(base(), &mut position, tsukegui);
    // 付け喰いでは先獅子が成立しない(第16条6項)ため、足の銅5cによる
    // 取り返しが含まれる(第16条5項)。
    assert_eq!(position.lion_capture_square(), None);
    assert!(is_legal(base(), &position, mv(msq(5, 'c'), msq(6, 'd'))));
}

#[test]
fn articles_16_8_to_16_10_a_go_between_as_the_only_foot_does_not_vanish_mid_move() {
    // 第16条8・9・10項・第12条13項に従い、唯一の足である仲人6gを第1
    // 段階で取っても、着手の途中で足が消滅したとは扱わず、着手全体を1手と
    // して足ありと判定する。
    let position = f12(Some(PieceKind::GoBetween), false);
    assert!(!is_legal(
        base(),
        &position,
        mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f'))
    ));
    // 跳びでは仲人が盤上に残り6fへ移動できる足であるため、こちらも含まれない。
    assert!(!is_legal(base(), &position, mv(msq(6, 'h'), msq(6, 'f'))));
    // 仲人を取って停止する着手は通常の捕獲として含まれる。禁止は同じ着手の
    // 第2段階で獅子を取ることだけである(第16条9項の境界)。
    assert!(is_legal(base(), &position, mv(msq(6, 'h'), msq(6, 'g'))));
}

#[test]
fn articles_16_8_to_16_10_a_pawn_as_the_only_foot_does_not_vanish_mid_move() {
    // 第16条8・9・10項の歩兵への拡張はchu-shogi.mdが敷衍と明記する。
    // 仲人と同一の判定になる。
    let position = f13();

    assert!(!is_legal(
        base(),
        &position,
        mv2(msq(6, 'd'), msq(6, 'e'), msq(6, 'f'))
    ));
    assert!(!is_legal(base(), &position, mv(msq(6, 'd'), msq(6, 'f'))));
}

#[test]
fn articles_13_4_and_16_3_a_captured_pawn_is_not_restored_to_block_slider_feet() {
    // 第13条4項・第16条3項・第16条8〜10項の適用範囲を確認する。歩5gは足で
    // なく角3iの斜線を遮っているだけである。喰い進みは付け喰いにならず、
    // 着手完了後の仮想盤面(歩は除かれている)で開通した角が足になるため
    // 含まれない。第16条8項は歩・仲人が足である場合の規定であり、足でない
    // 歩を復元して走りの利きを遮る根拠にはならない。
    let position = fixture(
        Color::Black,
        &[
            (msq(6, 'h'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'g'), piece(Color::White, PieceKind::Pawn)),
            (msq(3, 'i'), piece(Color::White, PieceKind::Bishop)),
        ],
    );
    assert!(!is_legal(
        base(),
        &position,
        mv2(msq(6, 'h'), msq(5, 'g'), msq(6, 'f'))
    ));
    // 跳びでは歩5gが盤上に残って角の斜線を実際に遮り、他に足がないため
    // 含まれる(第14条3項)。喰い進みと跳びで合法性が分かれる非自明な対。
    assert!(is_legal(base(), &position, mv(msq(6, 'h'), msq(6, 'f'))));
}

#[test]
fn articles_16_1_and_16_11_a_lion_captured_in_the_mid_square_is_a_valuable_piece() {
    // 第16条1・11項・第3条11号・第14条1項に従い、第1段階は隣接獅子の
    // 無条件捕獲、第2段階は経由升で価値ある駒(獅子は歩兵・仲人以外)を取った
    // 付け喰いとして、足(金7e)があっても成立する。1手で獅子2枚を取る。
    let mut position = fixture(
        Color::Black,
        &[
            (msq(6, 'h'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'g'), piece(Color::White, PieceKind::Lion)),
            (msq(6, 'f'), promoted_lion(Color::White)),
            (msq(7, 'e'), piece(Color::White, PieceKind::GoldGeneral)),
        ],
    );
    play(
        base(),
        &mut position,
        mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f')),
    );

    // 直後の「金7e×獅子6f」は含まれる(第16条5項。先獅子は不成立。第15条6項)。
    assert_eq!(position.lion_capture_square(), None);
    assert!(is_legal(base(), &position, mv(msq(7, 'e'), msq(6, 'f'))));
}

// ---------- 第29条 獅子に関するローカルルール ----------

#[test]
fn article_29_unconditional_non_lion_forbids_non_lion_recapture_regardless_of_foot() {
    // 第29条lion-counter:unconditional-non-lionに従い、足のないF9aでも、lion-counter:unconditional-non-lionでは非獅子による直後の
    // 取り返しが禁止される。標準規則とlion-counter:unconditional-non-lionを弁別する最小局面。
    let unconditional_non_lion = rules_of(&[
        RuleOption::LionCounterUnconditionalNonLion,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    let mut position = f9(false);
    play(
        unconditional_non_lion,
        &mut position,
        mv(msq(9, 'a'), msq(9, 'f')),
    );
    assert_legality_and_generation(
        unconditional_non_lion,
        &position,
        mv(msq(6, 'i'), msq(6, 'c')),
        false,
    );

    // 禁止は直後の1手だけであり、第15条4・5項と同じ時系列で失効する(境界)。
    play(
        unconditional_non_lion,
        &mut position,
        mv(msq(12, 'l'), msq(12, 'k')),
    );
    play(
        unconditional_non_lion,
        &mut position,
        mv(msq(1, 'a'), msq(1, 'b')),
    );
    assert!(is_legal(
        unconditional_non_lion,
        &position,
        mv(msq(6, 'i'), msq(6, 'c'))
    ));
}

#[test]
fn article_29_unconditional_non_lion_restricts_only_non_lion_pieces() {
    // 第29条lion-counter:unconditional-non-lion・第14条3項に従い、同一局面・同一手番で、lion-counter:unconditional-non-lionは非獅子
    // (横行)の取り返しだけを禁じ、獅子による捕獲は第14条だけに従う
    // (非隣接だが足なしなので合法)。
    let unconditional_non_lion = rules_of(&[
        RuleOption::LionCounterUnconditionalNonLion,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    let mut restricted = f19();
    play(
        unconditional_non_lion,
        &mut restricted,
        mv(msq(9, 'a'), msq(9, 'f')),
    );
    assert!(!is_legal(
        unconditional_non_lion,
        &restricted,
        mv(msq(2, 'c'), msq(6, 'c'))
    ));
    // 空升経由の2段階は跳びへ正準化されるため、獅子の捕獲は跳び形で観測する。
    assert!(is_legal(
        unconditional_non_lion,
        &restricted,
        mv(msq(6, 'e'), msq(6, 'c'))
    ));
}

#[test]
fn article_29_unconditional_non_lion_plus_kirin_promotion_recapture_reproduces_the_english_source_rule()
 {
    // 第29条lion-counter:unconditional-non-lion・kirin-promotion-recaptureおよび同条注記に従い、英語文献の原文規則はlion-counter:unconditional-non-lionとkirin-promotion-recaptureの
    // 併用で再現される。lion-counter:unconditional-non-lion単独では麒麟(捕獲時点で非獅子)による捕獲として
    // 足の有無によらず取り返しが禁止され、lion-counter:unconditional-non-lion＋kirin-promotion-recaptureでは例外が働く。
    let unconditional_non_lion = rules_of(&[
        RuleOption::LionCounterUnconditionalNonLion,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    let mut unconditional_non_lion_footed = f11(true);
    play(
        unconditional_non_lion,
        &mut unconditional_non_lion_footed,
        mvp(msq(6, 'e'), msq(6, 'c')),
    );
    assert!(!is_legal(
        unconditional_non_lion,
        &unconditional_non_lion_footed,
        mv(msq(5, 'b'), msq(6, 'c'))
    ));

    let unconditional_non_lion_kirin_promotion_recapture = rules_of(&[
        RuleOption::LionCounterUnconditionalNonLion,
        RuleOption::KirinPromotionRecapture,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    let mut exempted = f11(true);
    play(
        unconditional_non_lion_kirin_promotion_recapture,
        &mut exempted,
        mvp(msq(6, 'e'), msq(6, 'c')),
    );
    assert_legality_and_generation(
        unconditional_non_lion_kirin_promotion_recapture,
        &exempted,
        mv(msq(5, 'b'), msq(6, 'c')),
        true,
    );
}

#[test]
fn article_29_kirin_promotion_recapture_exempts_only_the_new_promoted_lion() {
    // 第29条kirin-promotion-recapture・第15条1項に従い、kirin-promotion-recaptureの例外は「その新しい獅子」だけに
    // 及び、既存の獅子9fへの先獅子の保護(足=銀9g)は残る。既存の獅子が
    // 麒麟由来の成獅子でも同じである。成獅子が同じ側に2枚並ぶ局面は初期配置
    // からは生じないが、例外の対象は駒の種類でなく、その着手で生じた獅子で決まる。
    let protected_kirin_promotion_recapture = rules_of(&[
        RuleOption::LionCounterProtected,
        RuleOption::KirinPromotionRecapture,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    for existing_lion in [
        piece(Color::Black, PieceKind::Lion),
        promoted_lion(Color::Black),
    ] {
        let mut position = f11a(existing_lion, true);
        play(
            protected_kirin_promotion_recapture,
            &mut position,
            mvp(msq(6, 'e'), msq(6, 'c')),
        );

        assert!(
            is_legal(
                protected_kirin_promotion_recapture,
                &position,
                mv(msq(5, 'b'), msq(6, 'c'))
            ),
            "{existing_lion:?}"
        );
        assert!(
            !is_legal(
                protected_kirin_promotion_recapture,
                &position,
                mv(msq(9, 'a'), msq(9, 'f'))
            ),
            "{existing_lion:?}"
        );
    }
}

#[test]
fn article_29_per_step_protection_adopts_stage_wise_foot_judgement() {
    // 第29条per-step-protectionに従い、唯一の足である仲人を第1段階で取った直後に
    // 足が消滅したと判定し、喰い進みを認める(第16条8〜10項の不適用)。
    // 跳びでは足の駒が盤上に残るため、per-step-protectionでも含まれない。
    let per_step_protection = rules_of(&[
        RuleOption::LionCounterProtected,
        RuleOption::PerStepProtection,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);
    let go_between = f12(Some(PieceKind::GoBetween), false);
    assert!(is_legal(
        per_step_protection,
        &go_between,
        mv2(msq(6, 'h'), msq(6, 'g'), msq(6, 'f'))
    ));
    assert!(!is_legal(
        per_step_protection,
        &go_between,
        mv(msq(6, 'h'), msq(6, 'f'))
    ));

    // 足でない歩の除去で開通する走りの足は、per-step-protectionでも有効である(第13条4項)。
    let opened_slider = fixture(
        Color::Black,
        &[
            (msq(6, 'h'), piece(Color::Black, PieceKind::Lion)),
            (msq(6, 'f'), piece(Color::White, PieceKind::Lion)),
            (msq(5, 'g'), piece(Color::White, PieceKind::Pawn)),
            (msq(3, 'i'), piece(Color::White, PieceKind::Bishop)),
        ],
    );
    assert!(!is_legal(
        per_step_protection,
        &opened_slider,
        mv2(msq(6, 'h'), msq(5, 'g'), msq(6, 'f'))
    ));
    assert!(is_legal(
        per_step_protection,
        &opened_slider,
        mv(msq(6, 'h'), msq(6, 'f'))
    ));
}

#[test]
fn article_29_protected_non_lion_limits_senjishi_to_non_lion_recaptures() {
    // 第29条lion-counter:protected-non-lion: 非獅子が獅子を取った直後、足のある残存獅子を獅子で
    // 取り返す着手は認めるが、非獅子による取り返しは禁止したままとする。
    let protected_non_lion = rules_of(&[
        RuleOption::LionCounterProtectedNonLion,
        RuleOption::PromotionStandard,
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::ExhaustionStandard,
    ]);

    let mut adjacent_protected_non_lion = f17();
    play(
        protected_non_lion,
        &mut adjacent_protected_non_lion,
        mv(msq(9, 'a'), msq(9, 'f')),
    );
    assert!(is_legal(
        protected_non_lion,
        &adjacent_protected_non_lion,
        mv(msq(6, 'd'), msq(6, 'c'))
    ));

    let mut non_lion = f16();
    play(
        protected_non_lion,
        &mut non_lion,
        mv(msq(9, 'a'), msq(9, 'f')),
    );
    assert_legality_and_generation(
        protected_non_lion,
        &non_lion,
        mv(msq(2, 'c'), msq(6, 'c')),
        false,
    );
}
