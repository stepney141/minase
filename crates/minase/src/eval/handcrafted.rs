//! 駒割と最小限のPSTからなる手書きの評価関数v0。
//! 探索からは呼ばれず、学習した評価関数の比較用に残す。
//! 理由は`docs/adr/search-with-an-evalfile-nnue-and-allow-the-embedded-pst-and-fm-only-in-the-browser-session.md`にある。

use minase_core::board::{BOARD_FILES, BOARD_RANKS, BOARD_SQUARE_COUNT, Square};
use minase_core::piece::{Color, PIECE_KIND_COUNT, PieceKind};
use minase_core::position::Position;

/// 静的評価値の絶対値上限。
const EVALUATION_LIMIT: i32 = 28_999;

// 出典: H. G. Muller, HaChu (https://github.com/ddugovic/hachu) の
// variant.cにあるchuPieces[]。歩兵=40の値を2.5倍し、0.5は切り上げて
// 歩兵=100のセンチポーンへ換算した。
//
// HaChuの王将・玉将=280、太子=270は、王駒捕獲を終局とする前提の値なので
// 採用しない。王駒を2枚持つ側の1枚目の喪失も評価へ反映するため、王将・
// 玉将と太子は獅子を上回る2600とする(第20条第3項から第5項まで)。
const PIECE_VALUES: [i32; PIECE_KIND_COUNT] = [
    100,   // 歩兵
    125,   // 仲人
    375,   // 香車
    375,   // 反車
    500,   // 横行
    500,   // 竪行
    625,   // 角行
    750,   // 飛車
    875,   // 龍馬
    1_000, // 龍王
    1_500, // 奔王
    2_600, // 王将・玉将
    503,   // 醉象
    375,   // 猛豹
    380,   // 盲虎
    250,   // 銅将
    250,   // 銀将
    378,   // 金将
    385,   // 麒麟
    383,   // 鳳凰
    2_500, // 獅子
    2_600, // 太子
    875,   // 白駒
    625,   // 鯨鯢
    1_000, // 飛牛
    1_000, // 奔猪
    750,   // 飛鹿
    1_250, // 角鷹
    1_375, // 飛鷲
];

/// 成れる駒の前進を評価する先手用PST。
const FORWARD_PST: [i32; BOARD_SQUARE_COUNT] = build_forward_pst();
/// 王駒の自陣側待機を評価する先手用PST。
const ROYAL_PST: [i32; BOARD_SQUARE_COUNT] = build_royal_pst();
/// 獅子と奔王の中央性を評価する先手用PST。
const CENTRAL_PST: [i32; BOARD_SQUARE_COUNT] = build_central_pst();

/// 前進PSTを作る。段が進むごとに1升あたり2の等差で加点する。
const fn build_forward_pst() -> [i32; BOARD_SQUARE_COUNT] {
    let mut table = [0; BOARD_SQUARE_COUNT];
    let mut index = 0;
    while index < BOARD_SQUARE_COUNT {
        table[index] = (index / BOARD_FILES as usize) as i32 * 2;
        index += 1;
    }
    table
}

/// 王駒PSTを作る。最下段16、その1段前10、以遠は0を与える。
const fn build_royal_pst() -> [i32; BOARD_SQUARE_COUNT] {
    let mut table = [0; BOARD_SQUARE_COUNT];
    let mut index = 0;
    while index < BOARD_SQUARE_COUNT {
        table[index] = match index / BOARD_FILES as usize {
            0 => 16,
            1 => 10,
            _ => 0,
        };
        index += 1;
    }
    table
}

/// 中央性PSTを作る。盤中心へのチェビシェフ距離に応じて最大12を加点する。
const fn build_central_pst() -> [i32; BOARD_SQUARE_COUNT] {
    let mut table = [0; BOARD_SQUARE_COUNT];
    let mut index = 0;
    while index < BOARD_SQUARE_COUNT {
        let file = index % BOARD_FILES as usize;
        let rank = index / BOARD_FILES as usize;
        // 盤中心は升間にあるため、座標を2倍して中心11との距離を整数で測る。
        let file_distance = (file * 2).abs_diff(11);
        let rank_distance = (rank * 2).abs_diff(11);
        let distance = if file_distance > rank_distance {
            file_distance
        } else {
            rank_distance
        };
        table[index] = if distance < 6 {
            12 - distance as i32 * 2
        } else {
            0
        };
        index += 1;
    }
    table
}

/// 固定表`PIECE_VALUES`の駒価値をセンチポーンで返す。
/// 学習器の`pst::removal::v0_piece_values`と`nnue::reference::removal`も駒除去差分の参照値に使うため、変更すると補助損失の参照が変わる。
/// 理由は`docs/adr/penalize-wrong-signed-piece-removal-differences.md`にある。
#[inline]
pub const fn piece_value(kind: PieceKind) -> i32 {
    PIECE_VALUES[kind.index()]
}

/// 現局面を手番側の視点からセンチポーンで評価する。
///
/// 駒割と最小限のPSTを先手視点で合計し、後手番では符号を反転する。
/// 詰み値の帯域と衝突しないよう、結果の絶対値は28999以下に制限する。
pub fn evaluate(position: &Position) -> i32 {
    let mut score = 0;
    for color in Color::ALL {
        let sign = match color {
            Color::Black => 1,
            Color::White => -1,
        };
        for square in position.pieces_of(color) {
            let kind = position
                .piece_at(square)
                .and_then(|piece| piece.kind())
                .expect("piece set must contain a valid piece");
            score += sign * (piece_value(kind) + positional_value(kind, color, square));
        }
    }

    let side_score = match position.side_to_move() {
        Color::Black => score,
        Color::White => -score,
    };
    side_score.clamp(-EVALUATION_LIMIT, EVALUATION_LIMIT)
}

/// 駒種に応じたPSTの加点を、後手は盤を上下反転した先手視点で返す。
fn positional_value(kind: PieceKind, color: Color, square: Square) -> i32 {
    let owner_rank = match color {
        Color::Black => square.rank(),
        Color::White => BOARD_RANKS - 1 - square.rank(),
    };
    square_value(kind, owner_rank, square.file())
}

/// 駒の持ち主から見た段と筋に対応する位置評価をセンチポーンで返す。
/// 段0は自陣の最下段であり、成りビットによらず駒種の成り可否を使う。
///
/// # Panics
/// 段または筋が盤の範囲0〜11を外れる場合にパニックする。
pub fn square_value(kind: PieceKind, owner_rank: u8, file: u8) -> i32 {
    assert!(owner_rank < BOARD_RANKS && file < BOARD_FILES);
    let black_index = owner_rank as usize * BOARD_FILES as usize + file as usize;
    let mut value = 0;
    if kind.can_promote() {
        value += FORWARD_PST[black_index];
    }
    if matches!(kind, PieceKind::King | PieceKind::CrownPrince) {
        value += ROYAL_PST[black_index];
    }
    if matches!(kind, PieceKind::Lion | PieceKind::FreeKing) {
        value += CENTRAL_PST[black_index];
    }
    value
}

#[cfg(test)]
mod tests {
    // 期待値の根拠は本ファイルのPIECE_VALUESとその出典のコメント、
    // およびchu-shogi.md第5条と第20条に限る。PSTの個別値は固定しない。

    use super::*;
    use minase_core::piece::PieceCode;
    use minase_core::test_util::{position_from_codes, sq};

    // chu-shogi.md第5条の初期配置は王将⇄玉将の対応を除き点対称で
    // あり、negamax（`crate::search`のdocコメント）が要求する手番対称性の下で
    // 自己対称局面の評価は0でなければならない。
    #[test]
    fn initial_position_evaluates_to_zero_for_either_side_to_move() {
        let initial = Position::initial();
        assert_eq!(evaluate(&initial), 0);

        // 同一配置を後手番として評価しても0になる。
        let pieces: Vec<(Square, PieceCode)> = Square::all()
            .filter_map(|square| initial.piece_at(square).map(|piece| (square, piece)))
            .collect();
        let white_to_move = position_from_codes(Color::White, &pieces);
        assert_eq!(evaluate(&white_to_move), 0);
    }

    // 実装契約として、`crate::search`のdocコメントが定めるfail-soft negamaxは
    // 静的評価の手番対称性を要件とする。局面Pの先手視点評価と、Pを180度回転して
    // 所有者を入れ替えた局面P'の後手視点評価は一致しなければならない。
    // PSTの個別値を固定せず、先後で異なるテーブル参照などの対称性の破れを
    // 検出する。
    #[test]
    fn evaluation_is_symmetric_under_180_degree_rotation() {
        let piece = |color, kind| PieceCode::new(color, kind).unwrap();
        let fixtures = [
            vec![
                (sq(5, 0), piece(Color::Black, PieceKind::King)),
                (sq(7, 5), piece(Color::Black, PieceKind::Lion)),
                (sq(2, 3), piece(Color::Black, PieceKind::Rook)),
                (sq(6, 4), piece(Color::Black, PieceKind::Pawn)),
                (sq(6, 11), piece(Color::White, PieceKind::King)),
                (sq(5, 10), piece(Color::White, PieceKind::GoldGeneral)),
                (sq(9, 8), piece(Color::White, PieceKind::Bishop)),
            ],
            vec![
                (sq(0, 0), piece(Color::Black, PieceKind::King)),
                (sq(4, 6), piece(Color::Black, PieceKind::DragonHorse)),
                (sq(11, 2), piece(Color::Black, PieceKind::Lance)),
                (sq(11, 11), piece(Color::White, PieceKind::King)),
                (
                    sq(10, 10),
                    PieceCode::new_promoted(Color::White, PieceKind::CrownPrince).unwrap(),
                ),
                (sq(3, 9), piece(Color::White, PieceKind::FreeKing)),
                (sq(8, 7), piece(Color::White, PieceKind::Pawn)),
            ],
        ];

        for pieces in fixtures {
            let original = position_from_codes(Color::Black, &pieces);
            // 180度回転（升(f, r)→(11−f, 11−r)）と所有者の入れ替え。王将⇄
            // 玉将は駒種として同一（chu-shogi.md第5条: 性能同一）に読み替える。
            let rotated_pieces: Vec<(Square, PieceCode)> = pieces
                .iter()
                .map(|&(square, piece)| {
                    let color = piece.color().unwrap().opposite();
                    let kind = piece.kind().unwrap();
                    let rotated_piece = if piece.is_promoted() {
                        PieceCode::new_promoted(color, kind).unwrap()
                    } else {
                        PieceCode::new(color, kind).unwrap()
                    };
                    (sq(11 - square.file(), 11 - square.rank()), rotated_piece)
                })
                .collect();
            let rotated = position_from_codes(Color::White, &rotated_pieces);
            assert_eq!(evaluate(&original), evaluate(&rotated));
        }
    }
}
