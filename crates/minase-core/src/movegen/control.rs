//! 駒の利きと到達升、および利きの逆引き。

use crate::attacks::{
    AttackTables, SpecialMovement, attack_tables, movement_profile, movement_profile_data,
};
use crate::board::{Bitboard, Direction, Square, step_square};
use crate::piece::{Color, PieceKind};
use crate::position::Position;

/// 指定した占有状態での駒の利きを返す。
/// 獅子を取った段階の直後の仮想盤面で足を判定する際に使う（chu-shogi.md第13条第4項と第9項）。
pub(crate) fn piece_control_with_occupancy(
    occupied: Bitboard,
    color: Color,
    kind: PieceKind,
    from: Square,
) -> crate::Bitboard {
    piece_control_with_tables(attack_tables(), occupied, color, kind, from)
}

impl Position {
    /// Returns the pseudo-attacks of a `color` piece of kind `kind` on `from` under `occupied`.
    ///
    /// Pseudo-attacks include fixed steps, sliding rays blocked by `occupied`, and the two-step
    /// reach of [`PieceKind::Lion`], [`PieceKind::HornedFalcon`], and [`PieceKind::SoaringEagle`],
    /// ignoring lion capture restrictions. `occupied` does not need to contain `from`.
    pub fn piece_control_with_occupancy(
        occupied: Bitboard,
        color: Color,
        kind: PieceKind,
        from: Square,
    ) -> Bitboard {
        piece_control_with_occupancy(occupied, color, kind, from)
    }

    /// Returns the pseudo-attacks of the piece on `square` under the current board occupancy.
    ///
    /// Includes fixed steps, sliding rays, and the two-step reach of [`PieceKind::Lion`],
    /// [`PieceKind::HornedFalcon`], and [`PieceKind::SoaringEagle`], without checking lion
    /// capture restrictions.
    ///
    /// # Panics
    ///
    /// Panics if `square` does not contain a piece.
    pub fn piece_control(&self, square: Square) -> Bitboard {
        let piece = self
            .piece_at(square)
            .expect("piece control square must contain a piece");
        piece_control_with_occupancy(
            self.occupied(),
            piece.color().expect("board piece must have a color"),
            piece.kind().expect("board piece must have a kind"),
            square,
        )
    }

    // 根拠: 王手判定および審判層・repetition:fourfold-drawの攻撃的着手判定が依存する疑似利きと合法捕獲の一致（chu-shogi.md 第8条）。
    /// Returns the squares of `color` pieces whose pseudo-attacks reach `square` under `occupied`.
    ///
    /// A square belongs to the returned [`Bitboard`] if and only if it holds a `color` piece in
    /// `self`, is present in `occupied`, and `square` lies in
    /// [`Self::piece_control_with_occupancy`] computed with the same `occupied` mask. Sliding
    /// blockers are taken from `occupied`, and intersecting with `occupied` prevents pieces
    /// removed during a static exchange sequence from reappearing as fixed or special attackers.
    ///
    /// Under the actual board occupancy, pseudo-attacks to a non-lion enemy square (such as a
    /// royal piece) coincide with the existence of a legal capture of that square. For an enemy
    /// lion, lion capture restrictions may still forbid the capture.
    pub fn attackers_to_by(&self, color: Color, square: Square, occupied: Bitboard) -> Bitboard {
        let tables = attack_tables();
        (ordinary_attackers_to(tables, self, color, square, occupied)
            | special_attackers_to(tables, self, color, square))
            & occupied
    }
}

/// 固定利きと走りを逆引きし、`square`へ届く`color`側の駒を返す。
///
/// 全固定移動が5×5近傍に収まるので、その範囲で相対升ごとの駒種集合に含まれる駒を調べる。
/// 走りは`square`から8方向の最初の遮蔽駒を求め、それが指定側の駒であり、
/// 逆方向へ走る動きの定義を持つ場合に加える。全プロファイルの
/// 走りは距離無制限なので、この判定は駒種ごとの走り計算と同値である。
fn ordinary_attackers_to(
    tables: &AttackTables,
    position: &Position,
    color: Color,
    square: Square,
    occupied: Bitboard,
) -> Bitboard {
    let mut attackers = Bitboard::EMPTY;
    let own = position.pieces_of(color) & occupied;
    for from in tables.neighbourhood(square) & own {
        let kinds = tables.fixed_attacker_kinds(color, square, from);
        if kinds & tables.kind_bit_by_code(position.code_at(from)) != 0 {
            attackers.set(from);
        }
    }
    attackers
        | sliding_attackers_to::<true>(tables, position, color, square, occupied)
        | sliding_attackers_to::<false>(tables, position, color, square, occupied)
}

/// 生値が増える方向と減る方向を別々に走査し、最初の遮蔽駒の逆方向の走りを調べる。
/// 遮蔽升は引数の占有から選び、駒コードは実際の盤面から読むため、占有から除いた駒は遮蔽駒にならない。
/// 呼び出し元が仮の占有に加える升は実際の盤面では空升、相手駒の升、または移動元であり、表引きの結果は同じ駒コードから所属を調べて駒種を復号する方式と一致する。
fn sliding_attackers_to<const INCREASING: bool>(
    tables: &AttackTables,
    position: &Position,
    color: Color,
    square: Square,
    occupied: Bitboard,
) -> Bitboard {
    let directions = if INCREASING {
        [
            Direction::East,
            Direction::North,
            Direction::NorthEast,
            Direction::NorthWest,
        ]
    } else {
        [
            Direction::West,
            Direction::South,
            Direction::SouthEast,
            Direction::SouthWest,
        ]
    };
    let mut attackers = Bitboard::EMPTY;
    for direction in directions {
        let blockers = tables.ray(square, direction) & occupied;
        let blocker = if INCREASING {
            blockers.lsb()
        } else {
            blockers.msb()
        };
        let Some(blocker) = blocker else {
            continue;
        };
        let mask = tables.slide_mask_by_code(color, position.code_at(blocker));
        if (mask >> direction.opposite().index()) & 1 != 0 {
            attackers.set(blocker);
        }
    }
    attackers
}

/// 特殊移動の到達範囲を逆引きし、`square`へ届く`color`側の駒を返す。
/// 特殊移動を持つ駒種は獅子、角鷹および飛鷲だけなので、その3種だけを調べる。
fn special_attackers_to(
    tables: &AttackTables,
    position: &Position,
    color: Color,
    square: Square,
) -> Bitboard {
    let mut attackers = Bitboard::EMPTY;
    for kind in [
        PieceKind::Lion,
        PieceKind::HornedFalcon,
        PieceKind::SoaringEagle,
    ] {
        let pieces = position.pieces_of_kind(color, kind);
        if pieces.is_empty() {
            continue;
        }
        match movement_profile_data(movement_profile(kind)).special {
            SpecialMovement::None => {}
            SpecialMovement::Lion => {
                attackers |= (tables.king_steps(square) | tables.lion_jumps(square)) & pieces;
            }
            SpecialMovement::LionLike(profile) => {
                for relative in profile.directions {
                    let reverse = relative.for_color(color).opposite();
                    if let Some(first) = step_square(square, reverse) {
                        if pieces.contains(first) {
                            attackers.set(first);
                        }
                        if let Some(second) = step_square(first, reverse)
                            && pieces.contains(second)
                        {
                            attackers.set(second);
                        }
                    }
                }
            }
        }
    }
    attackers
}

/// 駒の利き(固定利き・走り・特殊移動の到達範囲)を計算して返す。
fn piece_control_with_tables(
    tables: &AttackTables,
    occupied: Bitboard,
    color: Color,
    kind: PieceKind,
    from: Square,
) -> Bitboard {
    let profile_id = movement_profile(kind);
    let profile = movement_profile_data(profile_id);
    let mut result = piece_control_without_special(tables, occupied, color, kind, from);

    match profile.special {
        SpecialMovement::None => {}
        SpecialMovement::Lion => {
            result |= tables.king_steps(from) | tables.lion_jumps(from);
        }
        SpecialMovement::LionLike(lion_like) => {
            for direction in lion_like.directions {
                let direction = direction.for_color(color);
                if let Some(first) = crate::board::step_square(from, direction) {
                    result.set(first);
                    if let Some(second) = crate::board::step_square(first, direction) {
                        result.set(second);
                    }
                }
            }
        }
    }
    result
}

/// 特殊移動の第1段階だけで停止する場合の到達升を返す。
pub(super) fn special_step_destinations(
    tables: &AttackTables,
    color: Color,
    from: Square,
    special: SpecialMovement,
) -> Bitboard {
    match special {
        SpecialMovement::None => Bitboard::EMPTY,
        SpecialMovement::Lion => tables.king_steps(from),
        SpecialMovement::LionLike(profile) => {
            let mut destinations = Bitboard::EMPTY;
            for relative in profile.directions {
                if let Some(first) = crate::board::step_square(from, relative.for_color(color)) {
                    destinations.set(first);
                }
            }
            destinations
        }
    }
}

/// 特殊移動を除いた駒の利き(固定利きと走りのみ)を返す。
pub(super) fn piece_control_without_special(
    tables: &AttackTables,
    occupied: Bitboard,
    color: Color,
    kind: PieceKind,
    from: Square,
) -> Bitboard {
    let profile_id = movement_profile(kind);
    let profile = movement_profile_data(profile_id);
    let mut result = tables.fixed(color, profile_id, from);
    for slide in profile.slides {
        result |= tables.sliding_control(from, slide.direction.for_color(color), occupied);
    }
    result
}

/// 固定利きと走りによって`from`から`to`へ届くかを返す。
/// 固定利きと遮蔽なしの範囲で絞り、到達升を含む1方向だけ遮蔽を調べるので、
/// `piece_control_without_special(...).contains(to)`と同じ判定になる。
pub(super) fn reaches_without_special(
    tables: &AttackTables,
    occupied: Bitboard,
    color: Color,
    kind: PieceKind,
    from: Square,
    to: Square,
) -> bool {
    let id = movement_profile(kind);
    if tables.fixed(color, id, from).contains(to) {
        return true;
    }
    if !tables.reach(color, id, from).contains(to) {
        return false;
    }
    movement_profile_data(id).slides.iter().any(|slide| {
        let direction = slide.direction.for_color(color);
        tables.ray(from, direction).contains(to)
            && tables
                .sliding_control(from, direction, occupied)
                .contains(to)
    })
}

/// 固定利きと走りによって取れる`enemy`の升だけを返す。`enemy`は占有升の部分集合とする。
/// 遮蔽なしの範囲で絞り、各走り線では最初の遮蔽駒だけを調べるので、
/// 結果は`piece_control_without_special(...) & enemy`と一致する。
pub(super) fn capture_targets_without_special(
    tables: &AttackTables,
    occupied: Bitboard,
    color: Color,
    kind: PieceKind,
    from: Square,
    enemy: Bitboard,
) -> Bitboard {
    let id = movement_profile(kind);
    if !tables.reach(color, id, from).intersects(enemy) {
        return Bitboard::EMPTY;
    }
    let mut captures = tables.fixed(color, id, from) & enemy;
    for slide in movement_profile_data(id).slides {
        let direction = slide.direction.for_color(color);
        if tables.ray(from, direction).intersects(enemy)
            && let Some(blocker) = tables.first_blocker(from, direction, occupied)
            && enemy.contains(blocker)
        {
            captures.set(blocker);
        }
    }
    captures
}
