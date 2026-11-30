//! Compact 1-byte piece codes stored on board squares.

use super::color::Color;
use super::kind::PieceKind;

/// A compact 1-byte code representing a board square's occupant.
///
/// A `PieceCode` encodes the owning [`Color`], active [`PieceKind`], and whether the piece is
/// promoted, plus sentinel values for empty squares ([`PieceCode::EMPTY`]) and off-board walls
/// ([`PieceCode::WALL`]). The exact bit layout is an internal representation detail; use the
/// constructors, accessors, and [`PieceCode::table_index`] instead of relying on raw byte values.
///
/// # Examples
///
/// ```
/// use minase_core::{Color, PieceCode, PieceKind};
///
/// let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).expect("pawn exists unpromoted");
/// assert_eq!(pawn.color(), Some(Color::Black));
/// assert_eq!(pawn.kind(), Some(PieceKind::Pawn));
/// assert!(!pawn.is_promoted());
///
/// let promoted = pawn.promote().expect("pawn promotes to gold general");
/// assert_eq!(promoted.kind(), Some(PieceKind::GoldGeneral));
/// assert!(promoted.is_promoted());
/// assert_eq!(promoted.promote(), None);
///
/// // Promoted-only piece kinds cannot be created unpromoted.
/// assert_eq!(PieceCode::new(Color::Black, PieceKind::CrownPrince), None);
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PieceCode(u8);

impl PieceCode {
    /// Sentinel code representing an empty square.
    pub const EMPTY: Self = Self(0);
    /// Sentinel code representing an off-board boundary square.
    pub const WALL: Self = Self(0xff);

    /// Returns this code as a `0..256` index for flat lookup tables.
    ///
    /// The numeric values and bit assignments are not part of the stable API contract.
    #[inline]
    pub const fn table_index(self) -> usize {
        self.0 as usize
    }

    /// 後手の駒を示すビット。
    const WHITE_BIT: u8 = 0x40;
    /// 成駒を示すビット。
    const PROMOTED_BIT: u8 = 0x20;
    /// 駒種番号を取り出すマスク。
    const KIND_MASK: u8 = 0x1f;

    /// 空升、番兵、および駒種の番号欄が1〜29の範囲外のコードには`None`を割り当てる表である。
    /// それ以外のコードには、番号欄の値から1を引いた添字に対応する駒種を割り当てる。
    const KIND_BY_CODE: [Option<PieceKind>; 256] = Self::build_kind_table();

    const fn build_kind_table() -> [Option<PieceKind>; 256] {
        let mut table = [None; 256];
        let mut index = 0;
        while index < table.len() {
            let code = Self(index as u8);
            let number = code.0 & Self::KIND_MASK;
            if !code.is_empty() && !code.is_wall() && number != 0 {
                table[index] = PieceKind::from_index(number - 1);
            }
            index += 1;
        }
        table
    }

    /// Creates an unpromoted piece code for `color` and `kind`.
    ///
    /// Returns `None` for kinds that exist on the board only as promoted pieces (such as
    /// [`PieceKind::CrownPrince`] or [`PieceKind::WhiteHorse`]).
    pub const fn new(color: Color, kind: PieceKind) -> Option<Self> {
        if !kind.can_exist_unpromoted() {
            return None;
        }
        Some(Self::from_parts(color, kind, false))
    }

    /// 検証済みの所有者、駒種および成り状態をコード化する。
    const fn from_parts(color: Color, kind: PieceKind, promoted: bool) -> Self {
        let color_bit = match color {
            Color::Black => 0,
            Color::White => Self::WHITE_BIT,
        };
        let promoted_bit = if promoted { Self::PROMOTED_BIT } else { 0 };
        Self(color_bit | promoted_bit | (kind as u8 + 1))
    }

    /// Creates a promoted piece code whose active kind is `kind`.
    ///
    /// Returns `None` if `kind` cannot appear as a promoted piece (that is, when
    /// [`PieceKind::unpromoted`] returns `None`).
    pub const fn new_promoted(color: Color, kind: PieceKind) -> Option<Self> {
        if kind.unpromoted().is_some() {
            Some(Self::from_parts(color, kind, true))
        } else {
            None
        }
    }

    /// Returns `true` if this code is [`Self::EMPTY`].
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == Self::EMPTY.0
    }

    /// Returns `true` if this code is [`Self::WALL`].
    #[inline]
    pub const fn is_wall(self) -> bool {
        self.0 == Self::WALL.0
    }

    /// Returns `true` if this code represents a promoted piece.
    #[inline]
    pub const fn is_promoted(self) -> bool {
        !self.is_empty() && !self.is_wall() && self.0 & Self::PROMOTED_BIT != 0
    }

    /// Returns the owning player, or `None` for [`Self::EMPTY`] and [`Self::WALL`].
    pub const fn color(self) -> Option<Color> {
        if self.is_empty() || self.is_wall() {
            None
        } else if self.0 & Self::WHITE_BIT == 0 {
            Some(Color::Black)
        } else {
            Some(Color::White)
        }
    }

    // 設計根拠: docs/adr/decode-piece-codes-through-256-entry-tables.md
    // 構築子で作れないコードでも、駒種番号欄が 1〜29 の範囲内なら対応する駒種を返す。
    /// Returns the active [`PieceKind`], or `None` for [`Self::EMPTY`], [`Self::WALL`], or an
    /// out-of-range kind field.
    pub const fn kind(self) -> Option<PieceKind> {
        Self::KIND_BY_CODE[self.table_index()]
    }

    // 規則参照: chu-shogi.md 第17条（成駒の再成禁止・成れない駒）。
    /// Returns the promoted form of this piece code, or `None` if it is empty, a wall, already
    /// promoted, or of a kind that cannot promote.
    pub const fn promote(self) -> Option<Self> {
        if self.is_promoted() {
            return None;
        }
        let Some(color) = self.color() else {
            return None;
        };
        let Some(kind) = self.kind() else {
            return None;
        };
        let Some(promoted_kind) = kind.promoted() else {
            return None;
        };
        Self::new_promoted(color, promoted_kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_decodes_every_byte() {
        for byte in 0..=u8::MAX {
            let expected = match (byte, byte & 0x1f) {
                (0x00 | 0xff, _) => None,
                (_, number @ 1..=29) => Some(PieceKind::ALL[usize::from(number) - 1]),
                _ => None,
            };
            assert_eq!(PieceCode(byte).kind(), expected, "code {byte:#04x}");
        }
    }

    #[test]
    fn kind_round_trips_constructible_codes() {
        assert_eq!(PieceCode::EMPTY.kind(), None);
        assert_eq!(PieceCode::WALL.kind(), None);
        for color in Color::ALL {
            for kind in PieceKind::ALL {
                if let Some(code) = PieceCode::new(color, kind) {
                    assert_eq!(code.kind(), Some(kind), "{color:?} {kind:?}");
                }
                if let Some(code) = PieceCode::new_promoted(color, kind) {
                    assert_eq!(code.kind(), Some(kind), "{color:?} promoted {kind:?}");
                }
            }
        }
    }
}
