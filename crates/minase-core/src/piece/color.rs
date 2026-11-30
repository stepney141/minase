//! Player colors and player count.

/// Number of players (`2`).
pub const COLOR_COUNT: usize = 2;

/// Player side (piece owner).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Color {
    /// First player (sente), advancing toward increasing [`Square::rank`](crate::Square::rank).
    Black = 0,
    /// Second player (gote), advancing toward decreasing [`Square::rank`](crate::Square::rank).
    White = 1,
}

impl Color {
    /// Both player colors in discriminant order (`[Color::Black, Color::White]`).
    pub const ALL: [Self; COLOR_COUNT] = [Self::Black, Self::White];

    /// Returns the `0..2` discriminant index for array lookup.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Returns the opposing player color.
    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Black => Self::White,
            Self::White => Self::Black,
        }
    }
}
