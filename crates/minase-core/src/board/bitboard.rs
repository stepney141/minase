//! Three-word (`[u64; 3]`) bitboard representing subsets of the 144 board squares.

use core::iter::FusedIterator;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not};

use super::square::Square;

/// A set of squares on the 12×12 board stored across three `u64` words.
///
/// Each bit index equals [`Square::raw`], so each `u64` word holds four 16-bit ranks. Bits
/// corresponding to sentinel files `12..16` are always zero. Bitwise operators (`&`, `|`, `^`,
/// `!`, and their assignment forms) implement set intersection, union, symmetric difference,
/// and complement over the 144 valid squares.
///
/// # Examples
///
/// ```
/// use minase_core::{Bitboard, Square};
///
/// let a = Square::new(0, 0).unwrap();
/// let b = Square::new(11, 11).unwrap();
///
/// let mut bb = Bitboard::EMPTY;
/// bb.set(a);
/// bb.set(b);
/// assert_eq!(bb.popcount(), 2);
/// assert!(bb.contains(a));
/// assert_eq!(bb.lsb(), Some(a));
/// assert_eq!(bb.msb(), Some(b));
/// assert_eq!(bb.iter().collect::<Vec<_>>(), vec![a, b]);
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
#[must_use]
pub struct Bitboard([u64; 3]);

const _: [(); 24] = [(); core::mem::size_of::<Bitboard>()];

impl Bitboard {
    /// Bitmask of valid squares (files `0..12` across 4 ranks) within one `u64` word.
    pub const VALID_WORD: u64 = 0x0fff_0fff_0fff_0fff;
    /// The empty bitboard containing no squares.
    pub const EMPTY: Self = Self([0; 3]);
    /// The full bitboard containing all 144 valid squares.
    pub const FULL: Self = Self([Self::VALID_WORD; 3]);

    /// Constructs a bitboard from three raw words, clearing any sentinel bits outside
    /// [`Self::VALID_WORD`].
    #[inline]
    pub const fn from_words(words: [u64; 3]) -> Self {
        Self([
            words[0] & Self::VALID_WORD,
            words[1] & Self::VALID_WORD,
            words[2] & Self::VALID_WORD,
        ])
    }

    /// Returns a reference to the underlying three `u64` words.
    #[inline]
    pub const fn words(&self) -> &[u64; 3] {
        &self.0
    }

    /// 全升を北へ1段移し、最北段から盤外へ出る升を除く。
    /// 16ビット単位の移動なので筋と番兵ビットは変わらない。
    #[inline]
    pub(crate) const fn shift_north(self) -> Self {
        Self([
            self.0[0] << 16,
            (self.0[1] << 16) | (self.0[0] >> 48),
            (self.0[2] << 16) | (self.0[1] >> 48),
        ])
    }

    /// 全升を南へ1段移し、最南段から盤外へ出る升を除く。
    /// 16ビット単位の移動なので筋と番兵ビットは変わらない。
    #[inline]
    pub(crate) const fn shift_south(self) -> Self {
        Self([
            (self.0[0] >> 16) | (self.0[1] << 48),
            (self.0[1] >> 16) | (self.0[2] << 48),
            self.0[2] >> 16,
        ])
    }

    /// Creates a bitboard containing only `square`.
    #[inline]
    pub fn from_square(square: Square) -> Self {
        let raw = square.raw_index();
        let mut words = [0; 3];
        words[(raw / 64).min(2)] = 1_u64 << (raw % 64);
        Self(words)
    }

    /// Creates a bitboard containing every square yielded by `squares`.
    pub fn from_squares(squares: impl IntoIterator<Item = Square>) -> Self {
        let mut result = Self::EMPTY;
        for square in squares {
            result.set(square);
        }
        result
    }

    /// Returns `true` if this bitboard contains no squares.
    #[inline]
    pub const fn is_empty(self) -> bool {
        (self.0[0] | self.0[1] | self.0[2]) == 0
    }

    /// Returns `true` if `self` and `other` share at least one square.
    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        ((self.0[0] & other.0[0]) | (self.0[1] & other.0[1]) | (self.0[2] & other.0[2])) != 0
    }

    /// Returns `true` if `square` is present in this bitboard.
    #[inline]
    pub fn contains(self, square: Square) -> bool {
        let raw = square.raw_index();
        self.0[(raw / 64).min(2)] & (1_u64 << (raw % 64)) != 0
    }

    /// Inserts `square` into this bitboard.
    #[inline]
    pub fn set(&mut self, square: Square) {
        let raw = square.raw_index();
        self.0[(raw / 64).min(2)] |= 1_u64 << (raw % 64);
    }

    /// Removes `square` from this bitboard.
    #[inline]
    pub fn clear(&mut self, square: Square) {
        let raw = square.raw_index();
        self.0[(raw / 64).min(2)] &= !(1_u64 << (raw % 64));
    }

    /// Returns the number of squares in this bitboard.
    #[inline]
    pub const fn popcount(self) -> u32 {
        self.0[0].count_ones() + self.0[1].count_ones() + self.0[2].count_ones()
    }

    /// Returns the square with the smallest [`Square::raw`] value, or `None` if empty.
    #[inline]
    pub fn lsb(self) -> Option<Square> {
        for (word_index, &word) in self.0.iter().enumerate() {
            if word != 0 {
                let raw = word_index * 64 + word.trailing_zeros() as usize;
                return Square::from_raw(raw as u8);
            }
        }
        None
    }

    /// Returns the square with the largest [`Square::raw`] value, or `None` if empty.
    #[inline]
    pub fn msb(self) -> Option<Square> {
        for word_index in (0..3).rev() {
            let word = self.0[word_index];
            if word != 0 {
                let raw = word_index * 64 + (63 - word.leading_zeros() as usize);
                return Square::from_raw(raw as u8);
            }
        }
        None
    }

    /// Removes and returns the square with the smallest [`Square::raw`] value, or `None` if empty.
    #[inline]
    pub fn pop_lsb(&mut self) -> Option<Square> {
        for (word_index, word) in self.0.iter_mut().enumerate() {
            if *word != 0 {
                let raw = word_index * 64 + word.trailing_zeros() as usize;
                *word &= *word - 1;
                return Square::from_raw(raw as u8);
            }
        }
        None
    }

    /// Removes and returns the square with the largest [`Square::raw`] value, or `None` if empty.
    #[inline]
    pub fn pop_msb(&mut self) -> Option<Square> {
        for word_index in (0..3).rev() {
            let word = self.0[word_index];
            if word != 0 {
                let bit = 63 - word.leading_zeros() as usize;
                self.0[word_index] &= !(1_u64 << bit);
                return Square::from_raw((word_index * 64 + bit) as u8);
            }
        }
        None
    }

    /// Returns an iterator over the contained squares in ascending [`Square::raw`] order.
    #[inline]
    pub fn iter(self) -> SquareIter {
        SquareIter { remaining: self }
    }
}

impl BitAnd for Bitboard {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self([
            self.0[0] & rhs.0[0],
            self.0[1] & rhs.0[1],
            self.0[2] & rhs.0[2],
        ])
    }
}

impl BitAndAssign for Bitboard {
    fn bitand_assign(&mut self, rhs: Self) {
        *self = *self & rhs;
    }
}

impl BitOr for Bitboard {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self([
            self.0[0] | rhs.0[0],
            self.0[1] | rhs.0[1],
            self.0[2] | rhs.0[2],
        ])
    }
}

impl BitOrAssign for Bitboard {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

impl BitXor for Bitboard {
    type Output = Self;
    fn bitxor(self, rhs: Self) -> Self {
        Self([
            self.0[0] ^ rhs.0[0],
            self.0[1] ^ rhs.0[1],
            self.0[2] ^ rhs.0[2],
        ])
    }
}

impl BitXorAssign for Bitboard {
    fn bitxor_assign(&mut self, rhs: Self) {
        *self = *self ^ rhs;
    }
}

impl Not for Bitboard {
    type Output = Self;
    fn not(self) -> Self {
        Self::from_words([!self.0[0], !self.0[1], !self.0[2]])
    }
}

/// Iterator over the squares of a [`Bitboard`] in ascending [`Square::raw`] order.
///
/// Implements [`DoubleEndedIterator`] to yield squares in descending order from the back.
#[derive(Clone, Debug)]
pub struct SquareIter {
    /// まだ走査していない升の集合。
    remaining: Bitboard,
}

impl Iterator for SquareIter {
    type Item = Square;

    fn next(&mut self) -> Option<Self::Item> {
        self.remaining.pop_lsb()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.remaining.popcount() as usize;
        (len, Some(len))
    }
}

impl DoubleEndedIterator for SquareIter {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.remaining.pop_msb()
    }
}

impl ExactSizeIterator for SquareIter {}
impl FusedIterator for SquareIter {}

impl IntoIterator for Bitboard {
    type Item = Square;
    type IntoIter = SquareIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for &Bitboard {
    type Item = Square;
    type IntoIter = SquareIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::super::square::BOARD_SQUARE_COUNT;
    use super::*;

    /// 決定的に構成した検査用の升集合標本を返す。空集合・全集合・単升・
    /// 構造的な部分集合を含む。
    fn sample_sets() -> Vec<Bitboard> {
        let corner_squares = [
            Square::new(0, 0).unwrap(),
            Square::new(11, 0).unwrap(),
            Square::new(0, 11).unwrap(),
            Square::new(11, 11).unwrap(),
            Square::new(5, 6).unwrap(),
        ];
        let mut sets = vec![Bitboard::EMPTY, Bitboard::FULL];
        sets.extend(corner_squares.map(Bitboard::from_square));
        sets.push(Bitboard::from_squares(
            Square::all().filter(|square| square.rank() == 0),
        ));
        sets.push(Bitboard::from_squares(
            Square::all().filter(|square| square.file() == 11),
        ));
        sets.push(Bitboard::from_squares(
            Square::all().filter(|square| square.dense_index() % 2 == 0),
        ));
        sets
    }

    /// 第4条の12段と第9条の前後1升移動。語境界をまたぎ、盤端では消える。
    #[test]
    fn rank_shifts_match_square_offsets_without_wrapping_or_sentinels() {
        for set in sample_sets()
            .into_iter()
            .chain(Square::all().map(Bitboard::from_square))
        {
            for (shifted, delta) in [(set.shift_north(), 1), (set.shift_south(), -1)] {
                let expected =
                    Bitboard::from_squares(set.iter().filter_map(|s| s.offset(0, delta)));
                assert_eq!(shifted, expected);
            }
        }
    }

    // 実装上の契約として、ビットボードは升の集合として振る舞う。
    // 追加・除去・所属・要素数・構築の各操作が集合の公理と一致し、内部語構成には依存しない。
    #[test]
    fn bitboard_acts_as_the_set_of_its_squares() {
        assert!(Bitboard::EMPTY.is_empty());
        assert_eq!(Bitboard::EMPTY.popcount(), 0);
        assert_eq!(Bitboard::FULL.popcount() as usize, BOARD_SQUARE_COUNT);
        for square in Square::all() {
            assert!(!Bitboard::EMPTY.contains(square));
            assert!(Bitboard::FULL.contains(square));
        }

        for square in Square::all() {
            let mut board = Bitboard::EMPTY;
            board.set(square);
            assert!(board.contains(square));
            assert_eq!(board.popcount(), 1);
            assert_eq!(board, Bitboard::from_square(square));
            // 追加は冪等、除去は逆操作、不在升の除去は無作用。
            board.set(square);
            assert_eq!(board.popcount(), 1);
            board.clear(square);
            assert!(board.is_empty());
            board.clear(square);
            assert!(board.is_empty());
        }

        for set in sample_sets() {
            // from_squaresは列挙した升をちょうど含む集合を作る。
            assert_eq!(Bitboard::from_squares(set.iter()), set);
            // 生ワードの往復は恒等である(語の構成自体は仮定しない)。
            assert_eq!(Bitboard::from_words(*set.words()), set);
            // 要素数は所属する升の個数と一致する。
            let member_count = Square::all().filter(|&square| set.contains(square)).count();
            assert_eq!(set.popcount() as usize, member_count);
        }
    }

    // 実装契約: ビット演算は升ごとの集合演算(和・積・対称差・補)と一致し、
    // 補集合は144升の宇宙に閉じる。intersectsは共通要素の存在と同値である。
    #[test]
    fn bitwise_operators_match_elementwise_set_operations() {
        let sets = sample_sets();
        for &a in &sets {
            // 補集合: 全升で所属が反転し、宇宙の外に要素を作らない。
            let complement = !a;
            for square in Square::all() {
                assert_eq!(complement.contains(square), !a.contains(square));
            }
            assert_eq!(
                complement.popcount() + a.popcount(),
                Bitboard::FULL.popcount()
            );
            assert_eq!(!complement, a, "二重補集合は恒等");

            for &b in &sets {
                for square in Square::all() {
                    assert_eq!(
                        (a | b).contains(square),
                        a.contains(square) || b.contains(square)
                    );
                    assert_eq!(
                        (a & b).contains(square),
                        a.contains(square) && b.contains(square)
                    );
                    assert_eq!(
                        (a ^ b).contains(square),
                        a.contains(square) != b.contains(square)
                    );
                }
                assert_eq!(a.intersects(b), !(a & b).is_empty());
            }
            assert_eq!(a ^ a, Bitboard::EMPTY);
        }
    }

    // 実装契約: 走査は含まれる升をちょうど1回ずつ、Squareの全順序の昇順に返す。
    // lsb/msbは走査の両端、pop_lsb/pop_msbによる取り尽くしも同じ列を返す。
    #[test]
    fn iteration_yields_each_contained_square_exactly_once_in_order() {
        for set in sample_sets() {
            let squares: Vec<_> = Square::all().filter(|&s| set.contains(s)).collect();
            assert_eq!(squares.len(), set.popcount() as usize);
            assert!(set.iter().eq(squares.iter().copied()), "ascending: {set:?}");
            assert!(
                set.iter().rev().eq(squares.iter().rev().copied()),
                "descending: {set:?}"
            );
            assert_eq!(set.lsb(), squares.first().copied());
            assert_eq!(set.msb(), squares.last().copied());

            let (mut ascending, mut descending) = (set, set);
            for (&first, &last) in squares.iter().zip(squares.iter().rev()) {
                assert_eq!(ascending.pop_lsb(), Some(first));
                assert_eq!(descending.pop_msb(), Some(last));
            }
            assert_eq!(ascending.pop_lsb(), None);
            assert_eq!(descending.pop_msb(), None);
            assert!(ascending.is_empty());
            assert!(descending.is_empty());

            let mut remaining = squares.iter().copied();
            let mut actual = set.iter();
            for index in 0..squares.len() {
                if index % 2 == 0 {
                    assert_eq!(actual.next(), remaining.next());
                } else {
                    assert_eq!(actual.next_back(), remaining.next_back());
                }
            }
            assert_eq!(actual.next(), None);
            assert_eq!(actual.next_back(), None);
        }
    }
}
