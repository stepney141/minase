//! 反復規則repetition:fourfold-drawの履歴と裁定、および不可逆手と攻撃的着手の判定。

use super::super::result::{DrawReason, GameResult, WinReason};
use super::repetition_key;
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::{Color, PieceKind};
use crate::position::{Position, Undo};
use crate::rules::RepetitionRule;
use std::collections::{HashMap, hash_map::Entry};

/// 第31条repetition:fourfold-drawの裁定に必要な連続可逆手数。
///
/// scalashogiの「局面ハッシュ履歴が12個を超える」に対応する。
/// 対局開始または不可逆手の直後の局面に可逆手12手分を加えると13局面になる。
const FOURFOLD_MIN_REVERSIBLE_PLIES: u32 = 12;

/// repetition:fourfold-drawで同一局面を判定するキー。
///
/// 局面本体と成り権保留状態（promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-only）のZobrist値をXORで合成して保持する。
/// 成り権保留状態はchu-shogi.md第24条第1項dに対応する。
/// 値の衝突は実用上無視できるものとし、完全な局面署名とは照合しない。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct FourfoldKey(u64);

impl FourfoldKey {
    /// 局面からrepetition:fourfold-drawの同一局面キーを作る。
    fn from_position(position: &Position) -> Self {
        Self(repetition_key(RepetitionRule::FourfoldDraw, position))
    }
}

/// repetition:fourfold-drawで追跡する1局面の出現状態。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FourfoldPositionState {
    /// この局面の出現回数。
    occurrences: u8,
    /// 最初に出現した時点の手数。
    first_ply: u32,
}

/// repetition:fourfold-drawの局面出現履歴と双方の攻撃連続数。
///
/// 対局開始または直前の不可逆手から可逆手が12手以上続き、同一局面が
/// 4回以上出現した場合に裁定する(第31条repetition:fourfold-draw)。
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct FourfoldHistory {
    /// 出現済み局面ごとの出現状態。
    positions: HashMap<FourfoldKey, FourfoldPositionState>,
    /// 対局者ごとの、直近まで連続した攻撃的着手の数。
    consecutive_attacking_moves: [u32; 2],
    /// 対局開始または直前の不可逆手からの連続可逆手数。
    reversible_plies: u32,
}

pub(crate) struct FourfoldUndo {
    consecutive_attacking_moves: [u32; 2],
    reversible_plies: u32,
}

impl FourfoldHistory {
    /// 対局者ごとの、直近まで連続した攻撃的着手の数を返す（第31条repetition:fourfold-draw）。
    pub(crate) const fn consecutive_attacking_moves(&self) -> [u32; 2] {
        self.consecutive_attacking_moves
    }

    /// 開始局面を第1回として記録した履歴を作る。
    pub(super) fn new(position: &Position) -> Self {
        Self {
            positions: HashMap::from([(
                FourfoldKey::from_position(position),
                FourfoldPositionState {
                    occurrences: 1,
                    first_ply: 0,
                },
            )]),
            consecutive_attacking_moves: [0; 2],
            reversible_plies: 0,
        }
    }

    /// 着手後の局面を記録し、4回以上出現していれば裁定結果を返す(第31条repetition:fourfold-draw)。
    ///
    /// 対局開始または直前の不可逆手から可逆手が12手以上続いていることを要する。
    pub(crate) fn record_move(
        &mut self,
        position: &Position,
        ply: u32,
        mover: Color,
        is_attacking: bool,
        irreversible: bool,
    ) -> Option<GameResult> {
        self.reversible_plies = if irreversible {
            0
        } else {
            self.reversible_plies
                .checked_add(1)
                .expect("a reversible sequence cannot exceed u32::MAX plies")
        };
        self.consecutive_attacking_moves =
            updated_attacking_counters(self.consecutive_attacking_moves, mover, is_attacking);
        let state = self
            .positions
            .entry(FourfoldKey::from_position(position))
            .or_insert(FourfoldPositionState {
                occurrences: 0,
                first_ply: ply,
            });
        state.occurrences += 1;
        if state.occurrences < 4 || self.reversible_plies < FOURFOLD_MIN_REVERSIBLE_PLIES {
            return None;
        }

        Some(fourfold_repetition_result(
            ply,
            state.first_ply,
            self.consecutive_attacking_moves,
        ))
    }

    pub(super) fn undo_state(&self) -> FourfoldUndo {
        FourfoldUndo {
            consecutive_attacking_moves: self.consecutive_attacking_moves,
            reversible_plies: self.reversible_plies,
        }
    }

    pub(super) fn unrecord(&mut self, key: u64, undo: FourfoldUndo) {
        let Entry::Occupied(mut entry) = self.positions.entry(FourfoldKey(key)) else {
            panic!("missing repetition:fourfold-draw occurrence to undo");
        };
        // Older occurrences retain their original first ply.
        if entry.get().occurrences == 1 {
            entry.remove();
        } else {
            entry.get_mut().occurrences -= 1;
        }
        self.consecutive_attacking_moves = undo.consecutive_attacking_moves;
        self.reversible_plies = undo.reversible_plies;
    }

    /// 仮想着手が4回目以降の出現を生じさせる場合の裁定結果を、履歴を変更せずに返す。
    ///
    /// 仮想着手を含めて可逆手が12手以上続くことを要する(第31条repetition:fourfold-draw)。
    /// 詰み判定（第21条第3項c・d）が回避手の即時勝利・引き分けを調べるために使う。
    /// 不可逆手、可逆手の不足、および出現回数の不足による早期終了を通過した場合にだけ、
    /// `is_attacking`を1回呼ぶ。攻撃的着手の判定は履歴を変えないので、
    /// 呼ぶ時点を遅らせても裁定の結果は変わらない。
    pub(crate) fn candidate_result(
        &self,
        position: &Position,
        ply: u32,
        mover: Color,
        is_attacking: impl FnOnce() -> bool,
        irreversible: bool,
    ) -> Option<GameResult> {
        if irreversible || self.reversible_plies < FOURFOLD_MIN_REVERSIBLE_PLIES - 1 {
            return None;
        }
        let state = self.positions.get(&FourfoldKey::from_position(position))?;
        if u16::from(state.occurrences) + 1 < 4 {
            return None;
        }
        let candidate_ply = ply
            .checked_add(1)
            .expect("a game cannot exceed u32::MAX plies");
        let counters =
            updated_attacking_counters(self.consecutive_attacking_moves, mover, is_attacking());
        Some(fourfold_repetition_result(
            candidate_ply,
            state.first_ply,
            counters,
        ))
    }
}

/// 4回目以降の同一局面出現に対するrepetition:fourfold-drawの裁定結果を返す(第31条repetition:fourfold-draw)。
///
/// 最初の同一局面の出現より後の着手から裁定時までを判定区間とし、
/// 最初の出現を生じさせた着手は含めない。
/// この区間の自分の全着手が攻撃的着手であった対局者が
/// 一方だけならその側の負け、それ以外は引き分けとする。
pub(crate) fn fourfold_repetition_result(
    ply: u32,
    first_ply: u32,
    consecutive_attacking_moves: [u32; 2],
) -> GameResult {
    let attackers = Color::ALL.map(|color| {
        // 最初の出現より後にその対局者が指した手数を、攻撃連続数が覆うかで判定する。
        let distance =
            moves_by_color_through(ply, color) - moves_by_color_through(first_ply, color);
        consecutive_attacking_moves[color.index()] >= distance
    });

    match attackers {
        [true, false] => GameResult::Win {
            winner: Color::White,
            reason: WinReason::Repetition,
        },
        [false, true] => GameResult::Win {
            winner: Color::Black,
            reason: WinReason::Repetition,
        },
        [false, false] | [true, true] => GameResult::Draw {
            reason: DrawReason::Repetition,
        },
    }
}

/// 着手側の攻撃連続数を、攻撃的着手なら1増やし、そうでなければ0へ戻す。
/// 実着手と仮想着手が同じ遷移を使い、相手側の値は保つ。
pub(crate) fn updated_attacking_counters(
    mut counters: [u32; 2],
    mover: Color,
    is_attacking: bool,
) -> [u32; 2] {
    let counter = &mut counters[mover.index()];
    if is_attacking {
        *counter = counter
            .checked_add(1)
            .expect("an attack sequence cannot exceed u32::MAX plies");
    } else {
        *counter = 0;
    }
    counters
}

/// 指定手数までに指定対局者が指した着手数を返す。先手が奇数手目を指す。
fn moves_by_color_through(ply: u32, color: Color) -> u32 {
    match color {
        Color::Black => ply / 2 + ply % 2,
        Color::White => ply / 2,
    }
}

/// 成り、捕獲、不成の歩兵・香車の着手を不可逆手と判定する(第31条repetition:fourfold-draw)。
pub(crate) fn move_is_irreversible(mv: Move, undo: &Undo) -> bool {
    mv.promote
        || undo.captured.iter().any(Option::is_some)
        || matches!(
            undo.moved_piece_before.kind(),
            Some(PieceKind::Pawn | PieceKind::Lance)
        )
}

// 根拠: chu-shogi.md 第8条、第31条repetition:fourfold-draw。判定区間は内部関数 `fourfold_repetition_result` に従う。
/// Returns whether `played` counts as an attacking move for `mover` under repetition rule repetition:fourfold-draw in
/// the resulting `position`.
///
/// A move is attacking if `mover` has a position-legal move capturing any opponent royal piece
/// (determined via pseudo-attacks because royal pieces are not lions), or if the piece that
/// moved to `played.to` has at least one position-legal capture (subject to lion capture
/// restrictions). Because a *jitto* ends on its origin square, it is treated identically and
/// counts as attacking if that piece can capture.
///
/// `position` must be the post-move position after `played`, with `mover`'s moved piece on
/// `played.to`.
///
/// # Panics
///
/// If `mover` does not attack an opponent royal piece, this may panic when `played.to` does not
/// contain a piece belonging to `mover`.
pub fn move_was_attacking(
    position: &Position,
    generator: &MoveGenerator,
    mover: Color,
    played: Move,
) -> bool {
    if position
        .royal_pieces(mover.opposite())
        .into_iter()
        .any(|royal| {
            !position
                .attackers_to_by(mover, royal, position.occupied())
                .is_empty()
        })
    {
        return true;
    }

    let probe = position.clone_with_side_to_move(mover);
    let mut base_moves = Vec::new();
    let mut moves = Vec::new();
    generator.generate_captures_from(&probe, played.to, &mut base_moves, &mut moves);
    !moves.is_empty()
}
