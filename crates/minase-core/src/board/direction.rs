//! Eight absolute compass directions on the 12×12 board.

use super::square::Square;

/// Total number of compass directions (`8`).
pub const DIRECTION_COUNT: usize = 8;

/// An absolute compass direction on the 12×12 board.
///
/// `North` increases internal [`Square::rank`] (forward for
/// [`Color::Black`](crate::Color::Black)), `South` decreases internal rank (forward for
/// [`Color::White`](crate::Color::White)), `East` increases internal [`Square::file`]
/// (toward USI file `1`), and `West` decreases internal file (toward USI file `12`).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Direction {
    /// East: `+1` internal file (toward USI file `1`).
    East = 0,
    /// West: `-1` internal file (toward USI file `12`).
    West = 1,
    /// North: `+1` internal rank ([`Color::Black`](crate::Color::Black)'s forward direction).
    North = 2,
    /// South: `-1` internal rank ([`Color::White`](crate::Color::White)'s forward direction).
    South = 3,
    /// Northeast: `+1` internal file, `+1` internal rank.
    NorthEast = 4,
    /// Northwest: `-1` internal file, `+1` internal rank.
    NorthWest = 5,
    /// Southeast: `+1` internal file, `-1` internal rank.
    SouthEast = 6,
    /// Southwest: `-1` internal file, `-1` internal rank.
    SouthWest = 7,
}

impl Direction {
    /// All eight compass directions in discriminant order.
    pub const ALL: [Self; DIRECTION_COUNT] = [
        Self::East,
        Self::West,
        Self::North,
        Self::South,
        Self::NorthEast,
        Self::NorthWest,
        Self::SouthEast,
        Self::SouthWest,
    ];

    /// Returns the `0..8` discriminant index for array lookup.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Returns the internal file delta (`-1`, `0`, or `1`) for one step in this direction.
    #[inline]
    pub const fn file_delta(self) -> i8 {
        match self {
            Self::East | Self::NorthEast | Self::SouthEast => 1,
            Self::West | Self::NorthWest | Self::SouthWest => -1,
            Self::North | Self::South => 0,
        }
    }

    /// Returns the internal rank delta (`-1`, `0`, or `1`) for one step in this direction.
    #[inline]
    pub const fn rank_delta(self) -> i8 {
        match self {
            Self::North | Self::NorthEast | Self::NorthWest => 1,
            Self::South | Self::SouthEast | Self::SouthWest => -1,
            Self::East | Self::West => 0,
        }
    }

    /// Returns the delta in sentinel-padded [`Square::raw`] coordinates (`rank_delta * 16 + file_delta`).
    #[inline]
    pub const fn raw_delta(self) -> i16 {
        self.rank_delta() as i16 * 16 + self.file_delta() as i16
    }

    /// Returns `true` if stepping in this direction increases [`Square::raw`].
    ///
    /// Ray scans use this flag to choose between [`Bitboard::lsb`](super::Bitboard::lsb) and
    /// [`Bitboard::msb`](super::Bitboard::msb) when locating the nearest blocker.
    #[inline]
    pub const fn increases_raw_index(self) -> bool {
        self.raw_delta() > 0
    }

    /// Returns the opposite compass direction.
    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::East => Self::West,
            Self::West => Self::East,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::NorthEast => Self::SouthWest,
            Self::NorthWest => Self::SouthEast,
            Self::SouthEast => Self::NorthWest,
            Self::SouthWest => Self::NorthEast,
        }
    }
}

/// Advances `square` by one step in `direction`, returning `None` if it leaves the board.
#[inline]
pub const fn step_square(square: Square, direction: Direction) -> Option<Square> {
    square.offset(direction.file_delta(), direction.rank_delta())
}
